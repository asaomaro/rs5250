//! Public locator capabilities carry local identity and generation without exposing wire handles.
use super::{
    Database, DatabaseFailure, DatabaseFailureCause, DatabaseStage, Deadline, StatementToken,
    exchange::{self, StatementReplyPolicy},
    execute, local_failure,
    registry::Token,
};
use crate::{
    client::{Delivery, Phase, connection::FramedConnection},
    database::{
        diagnostic::DiagnosticReply,
        error::{DatabaseErrorKind as Kind, Result},
        format::LocatorKind,
        limits::{OperationWork, RetainedLedger, RetentionLease},
        lob::{
            LobLength, LobOffset, LobOperation, LobRange, LobRecordKind, LobReply, LobRequest,
            LobUnit,
        },
        wire::OwnedRequest,
    },
};
use std::{fmt, mem::size_of};

mod text;
mod write;
pub use text::{LobTextChunk, TextReader};
pub use write::{LobWriteFailure, LobWriteResult};

/// An input locator belongs to one prepared statement and marker.
/// Dropping the token leaves the locator tracked for explicit cleanup.
/// ```compile_fail
/// use ts5250_hostserver::client::database::InputLobToken;
/// fn duplicate(token: InputLobToken) { let _ = token.clone(); }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::InputLobToken;
/// fn forge() -> InputLobToken { InputLobToken { inner: todo!() } }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::InputLobToken;
/// fn serialize(token: &InputLobToken) { let _ = serde_json::to_string(token); }
/// ```
pub struct InputLobToken {
    pub(super) inner: Token,
}

/// An output locator belongs to one result and column.
/// Ordinary row advancement and EOF do not revoke it.
/// ```compile_fail
/// use ts5250_hostserver::client::database::OutputLobToken;
/// fn duplicate(token: OutputLobToken) { let _ = token.clone(); }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::OutputLobToken;
/// fn forge() -> OutputLobToken { OutputLobToken { inner: todo!() } }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::OutputLobToken;
/// fn serialize(token: &OutputLobToken) { let _ = serde_json::to_string(token); }
/// ```
pub struct OutputLobToken {
    pub(super) inner: Token,
}

/// Borrow a checked input or output capability for an operation that supports both.
#[derive(Clone, Copy)]
pub enum LobTokenRef<'a> {
    Input(&'a InputLobToken),
    Output(&'a OutputLobToken),
}

impl<'a> LobTokenRef<'a> {
    pub(super) fn token(self) -> &'a Token {
        match self {
            Self::Input(token) => &token.inner,
            Self::Output(token) => &token.inner,
        }
    }
}

impl fmt::Debug for InputLobToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("InputLobToken { redacted }")
    }
}
impl fmt::Debug for OutputLobToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OutputLobToken { redacted }")
    }
}

/// The server's current length and complete diagnostic reply for one checked locator.
pub struct LobLengthResult {
    current: LobLength,
    diagnostics: DiagnosticReply,
    _lease: RetentionLease,
}

impl LobLengthResult {
    /// Inspect the reported total in its wire unit without allocating for it.
    pub const fn length(&self) -> LobLength {
        self.current
    }
    /// Borrow the reply diagnostics explicitly.
    pub fn diagnostics(&self) -> &DiagnosticReply {
        &self.diagnostics
    }
}

#[derive(Clone, Copy)]
struct Chunk {
    position: LobOffset,
    length: LobLength,
    next: LobOffset,
    record: Option<usize>,
}

impl Chunk {
    const fn end(self, current: LobLength) -> bool {
        self.next.units() == current.units()
    }

    fn bytes(self, reply: &LobReply) -> &[u8] {
        self.record
            .and_then(|index| reply.record(index))
            .and_then(|record| record.body())
            .unwrap_or(&[])
    }
}

/// An admitted bounded raw chunk, with its next position and the server's current length.
pub struct LobReadResult {
    current: LobLength,
    chunk: Chunk,
    reply: LobReply,
    diagnostics: DiagnosticReply,
    _lease: RetentionLease,
}

impl LobReadResult {
    /// Inspect the requested starting position.
    pub const fn position(&self) -> LobOffset {
        self.chunk.position
    }
    /// Inspect the actual returned length in the locator's wire unit.
    pub const fn length(&self) -> LobLength {
        self.chunk.length
    }
    /// Inspect the current total reported with this chunk.
    pub const fn current_length(&self) -> LobLength {
        self.current
    }
    /// Advance by the actual returned length.
    pub const fn next_position(&self) -> LobOffset {
        self.chunk.next
    }
    /// End is established by the current length, independently of a short chunk.
    pub const fn end(&self) -> bool {
        self.chunk.end(self.current)
    }
    /// Borrow only the checked body, without copying or converting it.
    pub fn bytes(&self) -> &[u8] {
        self.chunk.bytes(&self.reply)
    }
    /// Borrow the reply diagnostics explicitly.
    pub fn diagnostics(&self) -> &DiagnosticReply {
        &self.diagnostics
    }
}

impl fmt::Debug for LobLengthResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LobLengthResult { redacted }")
    }
}
impl fmt::Debug for LobReadResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LobReadResult { redacted }")
    }
}

#[derive(Clone, Copy)]
enum ReadRequest {
    Length,
    ConfirmWrite { end: LobOffset, truncate: bool },
    Chunk(LobRange),
}

struct ReadBody {
    current: LobLength,
    chunk: Option<Chunk>,
    reply: LobReply,
    diagnostics: DiagnosticReply,
}

impl Database {
    /// Acquire an input marker's existing host locator without sending a request.
    pub fn create_input_lob(
        &mut self,
        statement: &StatementToken,
        marker: usize,
        deadline: Deadline,
    ) -> std::result::Result<InputLobToken, DatabaseFailure> {
        let stage = DatabaseStage::CreateInputLob;
        self.ensure_available(stage)?;
        let absolute = deadline.absolute();
        absolute
            .check(Phase::DatabaseExchange, Delivery::NotSent)
            .map_err(|error| {
                DatabaseFailure::ready_input(DatabaseFailureCause::Transport(error.kind()), stage)
            })?;
        let result = (|| -> Result<_> {
            let mut lease = self.registry.counters.control.lease()?;
            let mut operation = lease.operation(&mut self.session)?;
            self.registry
                .resources
                .input_from_metadata(statement, marker, &mut operation)
        })();
        let token = match result {
            Ok(token) => token,
            Err(error) if matches!(error.kind(), Kind::Closed | Kind::Internal) => {
                self.framed.abort();
                return Err(local_failure(error.kind(), stage, Delivery::NotSent, 0));
            }
            Err(error) => return Err(DatabaseFailure::cursor_input(error.kind(), stage)),
        };
        if let Err(error) = absolute.check(Phase::DatabaseExchange, Delivery::NotSent) {
            // The registered host owner cannot be returned after the caller's deadline.
            self.framed.abort();
            return Err(DatabaseFailure::transport(error, stage, 0));
        }
        Ok(token)
    }

    /// Query the current length in the locator's wire unit without requesting data.
    pub async fn lob_length(
        &mut self,
        token: LobTokenRef<'_>,
        deadline: Deadline,
    ) -> std::result::Result<LobLengthResult, DatabaseFailure> {
        self.lob_read(token, ReadRequest::Length, deadline, |body, lease, _, _| {
            Ok(LobLengthResult {
                current: body.current,
                diagnostics: body.diagnostics,
                _lease: lease,
            })
        })
        .await
    }

    /// Read one positive bounded range. The returned body may end before the requested range.
    pub async fn read_lob_chunk(
        &mut self,
        token: LobTokenRef<'_>,
        range: LobRange,
        deadline: Deadline,
    ) -> std::result::Result<LobReadResult, DatabaseFailure> {
        self.lob_read(
            token,
            ReadRequest::Chunk(range),
            deadline,
            |body, lease, _, _| {
                Ok(LobReadResult {
                    current: body.current,
                    chunk: body.chunk.expect("validated chunk response"),
                    reply: body.reply,
                    diagnostics: body.diagnostics,
                    _lease: lease,
                })
            },
        )
        .await
    }

    /// A typed consumer shares the checked read and pays for its conversion before releasing the operation.
    async fn lob_read<T>(
        &mut self,
        token: LobTokenRef<'_>,
        request: ReadRequest,
        deadline: Deadline,
        finish: impl FnOnce(
            ReadBody,
            RetentionLease,
            &RetainedLedger,
            &mut OperationWork<'_>,
        ) -> std::result::Result<T, DatabaseFailure>,
    ) -> std::result::Result<T, DatabaseFailure> {
        let owner_size = size_of::<T>();
        let stage = match request {
            ReadRequest::Length | ReadRequest::ConfirmWrite { .. } => DatabaseStage::LobLength,
            ReadRequest::Chunk(_) => DatabaseStage::LobRead,
        };
        let phase = Phase::DatabaseExchange;
        self.ensure_available(stage)?;
        let absolute = deadline.absolute();
        absolute.check(phase, Delivery::NotSent).map_err(|error| {
            DatabaseFailure::ready_input(DatabaseFailureCause::Transport(error.kind()), stage)
        })?;
        let compression = self.options.compression();
        let ledger = &self.ledger;
        let admission =
            self.registry
                .prepare_lob_operation(token, &mut self.session, |context, work| {
                    let unit = locator_unit(context.kind);
                    let operation = match request {
                        ReadRequest::Length | ReadRequest::ConfirmWrite { .. } => {
                            LobOperation::Length(unit)
                        }
                        ReadRequest::Chunk(range) => {
                            if range.offset().unit() != unit || range.count().units() == 0 {
                                return Err(Kind::InvalidInput.into());
                            }
                            LobOperation::Read(range)
                        }
                    };
                    let encoded = LobRequest::new(context.target, operation, work)?
                        .encode_owned(ledger, work)?;
                    let encoded = exchange::physical_request(encoded, compression, work)?;
                    work.charge(u64::try_from(owner_size).map_err(|_| Kind::Overflow)?)?;
                    let lease = ledger.lease(owner_size, 1)?;
                    Ok((encoded, unit, lease))
                });
        let (mut budget, (encoded, unit, lease)) = match admission {
            Ok(admitted) => admitted,
            Err(error) if matches!(error.kind(), Kind::Closed | Kind::Internal) => {
                self.framed.abort();
                return Err(local_failure(error.kind(), stage, Delivery::NotSent, 0));
            }
            Err(error) => return Err(DatabaseFailure::cursor_input(error.kind(), stage)),
        };
        let mut operation = budget
            .operation(&mut self.session)
            .map_err(|error| DatabaseFailure::cursor_input(error.kind(), stage))?;
        let work = operation.work();
        let server_ccsid = self
            .attributes
            .record(0)
            .expect("open establishes final attributes")
            .server_ccsid();
        let policy = StatementReplyPolicy {
            deadline: absolute,
            compression,
            server_ccsid,
            stage,
            completed: 0,
            prepare: false,
        };
        let body = receive_lob_read(
            &mut self.framed,
            encoded,
            unit,
            request,
            policy,
            ledger,
            work,
        )
        .await?;
        let result = finish(body, lease, ledger, work);
        if let Err(error) = &result
            && error.connection_state() == super::ConversationState::Closed
        {
            self.framed.abort();
        }
        result
    }
}

fn locator_unit(kind: LocatorKind) -> LobUnit {
    match kind {
        LocatorKind::Dbclob => LobUnit::GraphicUnits,
        LocatorKind::Blob | LocatorKind::Clob => LobUnit::Bytes,
    }
}

async fn receive_lob_read(
    framed: &mut FramedConnection,
    encoded: OwnedRequest,
    unit: LobUnit,
    request: ReadRequest,
    policy: StatementReplyPolicy,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> std::result::Result<ReadBody, DatabaseFailure> {
    let StatementReplyPolicy {
        deadline,
        stage,
        completed,
        ..
    } = policy;
    let phase = Phase::DatabaseExchange;
    let exchange = framed
        .begin_database(encoded, work, deadline, phase)
        .await
        .map_err(|error| exchange::failure(error, stage, Delivery::NotSent, completed))?;
    let received = exchange::receive_diagnostic_reply(exchange, policy, ledger, work).await?;
    let diagnostics = received.diagnostics;
    let reply = match diagnostics
        .envelope()
        .try_share(work)
        .and_then(|envelope| LobReply::parse(envelope, unit, work))
    {
        Ok(reply) => reply,
        Err(error) => {
            return Err(exchange::diagnostic_failure(
                error.kind(),
                stage,
                completed,
                diagnostics,
            ));
        }
    };
    let (current, chunk) = match inspect_read_reply(&reply, request, &diagnostics, work) {
        Ok(admitted) => admitted,
        Err(cause) => {
            return Err(execute::business_failure(cause, stage, completed)
                .with_diagnostics(Some(diagnostics)));
        }
    };
    finish_lob_reply(received.exchange, policy, diagnostics).map(|diagnostics| ReadBody {
        current,
        chunk,
        reply,
        diagnostics,
    })
}

fn finish_lob_reply(
    exchange: crate::client::connection::Exchange<'_>,
    policy: StatementReplyPolicy,
    diagnostics: DiagnosticReply,
) -> std::result::Result<DiagnosticReply, DatabaseFailure> {
    if let Err(error) = policy
        .deadline
        .check(Phase::DatabaseExchange, Delivery::ReplyReceived)
        .and_then(|()| exchange.finish())
    {
        return Err(DatabaseFailure::closed(
            DatabaseFailureCause::Transport(error.kind()),
            Phase::DatabaseExchange,
            policy.stage,
            Delivery::ReplyReceived,
            super::BusinessCompletion::Unknown,
            policy.completed,
            Some(diagnostics),
        ));
    }
    Ok(diagnostics)
}

/// Validate the parameters permitted in a LOB write or free acknowledgment.
pub(super) fn validate_lob_ack_parameters(
    diagnostics: &DiagnosticReply,
    stage: DatabaseStage,
    work: &mut OperationWork<'_>,
) -> std::result::Result<(), DatabaseFailureCause> {
    let local = DatabaseFailureCause::Local;
    let envelope = diagnostics.envelope();
    work.charge(u64::try_from(envelope.parameter_count()).map_err(|_| local(Kind::Overflow))?)
        .map_err(|error| local(error.kind()))?;
    let mut empty_result_seen = false;
    for parameter in envelope.parameters() {
        match parameter.code_point() {
            0x3801..=0x3803 | 0x3807 => {}
            // D9: the host sends the empty DBBaseReplyDS extended-result marker for 0x1817.
            0x380e if stage == DatabaseStage::LobWrite && parameter.expose().is_empty() => {
                if std::mem::replace(&mut empty_result_seen, true) {
                    return Err(local(Kind::UnexpectedReply));
                }
            }
            _ => return Err(local(Kind::UnsupportedCapability)),
        }
    }
    Ok(())
}

/// An apparent LOB body never becomes a chunk until the entire reply and its current length agree.
fn inspect_read_reply(
    reply: &LobReply,
    request: ReadRequest,
    diagnostics: &DiagnosticReply,
    work: &mut OperationWork<'_>,
) -> std::result::Result<(LobLength, Option<Chunk>), DatabaseFailureCause> {
    let local = DatabaseFailureCause::Local;
    let mut length = None;
    let mut data = None;
    work.charge(u64::try_from(reply.record_count()).map_err(|_| local(Kind::Overflow))?)
        .map_err(|error| local(error.kind()))?;
    for index in 0..reply.record_count() {
        let record = reply.record(index).ok_or_else(|| local(Kind::Internal))?;
        match record.kind() {
            LobRecordKind::CurrentLength if length.is_none() => {
                length = Some(record.length().ok_or_else(|| local(Kind::Internal))?);
            }
            LobRecordKind::Data | LobRecordKind::EmptyData if data.is_none() => {
                data = Some((index, record.length()));
            }
            LobRecordKind::Other if matches!(record.code_point(), 0x3801..=0x3803 | 0x3807) => {}
            LobRecordKind::CurrentLength | LobRecordKind::Data | LobRecordKind::EmptyData => {
                return Err(local(Kind::UnexpectedReply));
            }
            LobRecordKind::UnsupportedLength | LobRecordKind::Other => {
                return Err(local(Kind::UnsupportedCapability));
            }
        }
    }
    execute::validate_semantics(diagnostics, false, work)?;
    let current = length.ok_or_else(|| local(Kind::UnexpectedReply))?;
    let count = data.and_then(|(_, count)| count);
    match request {
        ReadRequest::Length | ReadRequest::ConfirmWrite { .. } => {
            if count.is_some_and(|value| value.units() != 0) {
                return Err(local(Kind::UnexpectedReply));
            }
            if let ReadRequest::ConfirmWrite { end, truncate } = request
                && (current.units() < end.units() || (truncate && current.units() != end.units()))
            {
                return Err(local(Kind::UnexpectedReply));
            }
            Ok((current, None))
        }
        ReadRequest::Chunk(range) => {
            let length = count
                .unwrap_or(LobLength::new(current.unit(), 0).map_err(|error| local(error.kind()))?);
            let received =
                LobRange::new(range.offset(), length).map_err(|error| local(error.kind()))?;
            if length.units() > range.count().units()
                || received.end().units() > current.units()
                || (length.units() == 0 && received.end().units() != current.units())
            {
                return Err(local(Kind::UnexpectedReply));
            }
            Ok((
                current,
                Some(Chunk {
                    position: received.offset(),
                    length,
                    next: received.end(),
                    record: data.map(|(index, _)| index),
                }),
            ))
        }
    }
}
