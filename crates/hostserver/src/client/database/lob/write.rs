//! A write acknowledgment and its explicit length receipt share one deadline and operation budget.
use super::{
    Database, DatabaseFailure, DatabaseFailureCause, DatabaseStage, Deadline, DiagnosticReply,
    InputLobToken, Kind, LobLength, LobOffset, LobOperation, LobRange, LobRequest, LobTokenRef,
    OperationWork, ReadRequest, Result, RetentionLease, StatementReplyPolicy, exchange, execute,
    finish_lob_reply, local_failure, locator_unit, receive_lob_read, size_of,
};
use crate::{
    client::{Delivery, Phase, database::BusinessCompletion},
    database::{format::LocatorKind, limits::Resource, lob::WriteChunk},
};
use std::{error::Error, fmt};
use ts5250_ebcdic::strict::{StrictCodec, StrictError};

/// Both acknowledged responses for a locator write, in the original wire order.
pub struct LobWriteResult {
    current: LobLength,
    write: DiagnosticReply,
    length: DiagnosticReply,
    _lease: RetentionLease,
}

impl LobWriteResult {
    /// The current length observed by the explicit query after the write.
    pub const fn length(&self) -> LobLength {
        self.current
    }

    /// Diagnostics from the confirmed mutation.
    pub fn write_diagnostics(&self) -> &DiagnosticReply {
        &self.write
    }

    /// Diagnostics from the subsequent length query.
    pub fn length_diagnostics(&self) -> &DiagnosticReply {
        &self.length
    }
}

impl fmt::Debug for LobWriteResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LobWriteResult { redacted }")
    }
}

/// The failing stage, plus a write acknowledgment when only the subsequent confirmation failed.
pub struct LobWriteFailure {
    failure: DatabaseFailure,
    acknowledged: Option<(DiagnosticReply, RetentionLease)>,
}

impl LobWriteFailure {
    /// Inspect the failing exchange and any evidence returned by that exchange.
    pub fn failure(&self) -> &DatabaseFailure {
        &self.failure
    }

    /// Acknowledged write evidence survives a subsequent failure to confirm the length.
    pub fn write_diagnostics(&self) -> Option<&DiagnosticReply> {
        self.acknowledged
            .as_ref()
            .map(|(diagnostics, _)| diagnostics)
    }
}

impl From<DatabaseFailure> for LobWriteFailure {
    fn from(failure: DatabaseFailure) -> Self {
        Self {
            failure,
            acknowledged: None,
        }
    }
}

impl fmt::Debug for LobWriteFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LobWriteFailure")
            .field("failure", &self.failure)
            .field("acknowledged", &self.acknowledged.is_some())
            .finish_non_exhaustive()
    }
}

impl fmt::Display for LobWriteFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl Error for LobWriteFailure {}

#[allow(
    clippy::result_large_err,
    reason = "preserve both acquired reply owners without allocating on failure"
)]
impl Database {
    /// Write one nonempty bounded chunk at an explicit same-unit position.
    /// To append, query the current length and use it as the position.
    ///
    /// ```compile_fail
    /// use ts5250_hostserver::client::database::{Database, Deadline, OutputLobToken};
    /// use ts5250_hostserver::database::lob::LobOffset;
    /// async fn output_write(db: &mut Database, token: &OutputLobToken, offset: LobOffset, deadline: Deadline) {
    ///     db.write_lob_chunk(token, offset, b"chunk", deadline).await.unwrap();
    /// }
    /// ```
    pub async fn write_lob_chunk(
        &mut self,
        token: &InputLobToken,
        offset: LobOffset,
        body: &[u8],
        deadline: Deadline,
    ) -> std::result::Result<LobWriteResult, LobWriteFailure> {
        self.lob_write(token, offset, body, false, deadline).await
    }

    /// Send an empty truncate at a same-unit length and confirm the reported length.
    pub async fn truncate_lob(
        &mut self,
        token: &InputLobToken,
        length: LobLength,
        deadline: Deadline,
    ) -> std::result::Result<LobWriteResult, LobWriteFailure> {
        let offset = LobOffset::new(length.unit(), length.units()).map_err(|error| {
            DatabaseFailure::cursor_input(error.kind(), DatabaseStage::LobWrite)
        })?;
        self.lob_write(token, offset, &[], true, deadline).await
    }

    async fn lob_write(
        &mut self,
        token: &InputLobToken,
        offset: LobOffset,
        body: &[u8],
        truncate: bool,
        deadline: Deadline,
    ) -> std::result::Result<LobWriteResult, LobWriteFailure> {
        let stage = DatabaseStage::LobWrite;
        let phase = Phase::DatabaseExchange;
        if !self.framed.is_open() {
            return Err(local_failure(Kind::Closed, stage, Delivery::NotSent, 0).into());
        }
        let absolute = deadline.absolute();
        absolute.check(phase, Delivery::NotSent).map_err(|error| {
            DatabaseFailure::ready_input(DatabaseFailureCause::Transport(error.kind()), stage)
        })?;
        let compression = self.options.compression();
        let ledger = &self.ledger;
        let admission = self.registry.prepare_lob_operation(
            LobTokenRef::Input(token),
            &mut self.session,
            |context, work| {
                let unit = locator_unit(context.kind);
                if offset.unit() != unit || (!truncate && body.is_empty()) {
                    return Err(Kind::InvalidInput.into());
                }
                work.limits().check(Resource::ChunkBytes, body.len())?;
                validate_body(context.kind, context.ccsid, body, work)?;
                let chunk = WriteChunk::new(unit, body, ledger, work)?;
                let end = LobRange::new(offset, chunk.length())?.end();
                let write = LobRequest::new(
                    context.target,
                    LobOperation::Write {
                        offset,
                        chunk: &chunk,
                        truncate,
                    },
                    work,
                )?
                .encode_owned(ledger, work)?;
                let write = exchange::physical_request(write, compression, work)?;
                drop(chunk);
                let length = LobRequest::new(context.target, LobOperation::Length(unit), work)?
                    .encode_owned(ledger, work)?;
                let length = exchange::physical_request(length, compression, work)?;
                let size = size_of::<LobWriteResult>().max(size_of::<LobWriteFailure>());
                work.charge(u64::try_from(size).map_err(|_| Kind::Overflow)?)?;
                let lease = ledger.lease(size, 1)?;
                Ok((write, length, end, lease))
            },
        );
        let (mut budget, (write, length, end, lease)) = match admission {
            Ok(admitted) => admitted,
            Err(error) if matches!(error.kind(), Kind::Closed | Kind::Internal) => {
                self.framed.abort();
                return Err(local_failure(error.kind(), stage, Delivery::NotSent, 0).into());
            }
            Err(error) => return Err(DatabaseFailure::cursor_input(error.kind(), stage).into()),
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
        let exchange = self
            .framed
            .begin_database(write, work, absolute, phase)
            .await
            .map_err(|error| exchange::failure(error, stage, Delivery::NotSent, 0))?;
        let received = exchange::receive_diagnostic_reply(exchange, policy, ledger, work).await?;
        if let Err(cause) = inspect_ack(&received.diagnostics, work) {
            return Err(execute::business_failure(cause, stage, 0)
                .with_diagnostics(Some(received.diagnostics))
                .into());
        }
        let write = finish_lob_reply(received.exchange, policy, received.diagnostics)?;

        // JDLobLocator.writeData invalidates its cached length. Confirm through the same
        // bounded operation using a separately encoded 0x1816 (research F25/F60).
        let confirmation = receive_lob_read(
            &mut self.framed,
            length,
            end.unit(),
            ReadRequest::ConfirmWrite { end, truncate },
            StatementReplyPolicy {
                stage: DatabaseStage::LobWriteLength,
                completed: 1,
                ..policy
            },
            ledger,
            work,
        )
        .await;
        match confirmation {
            Ok(receipt) => Ok(LobWriteResult {
                current: receipt.current,
                write,
                length: receipt.diagnostics,
                _lease: lease,
            }),
            Err(failure) => Err(LobWriteFailure {
                failure: failure.with_completion(BusinessCompletion::Completed),
                acknowledged: Some((write, lease)),
            }),
        }
    }
}

fn validate_body(
    kind: LocatorKind,
    ccsid: u16,
    body: &[u8],
    work: &mut OperationWork<'_>,
) -> Result<()> {
    let ccsid = u32::from(ccsid);
    match kind {
        LocatorKind::Blob => return Ok(()),
        LocatorKind::Clob => {
            if !ts5250_ebcdic::codec_for_ccsid(ccsid).is_ok_and(|codec| !codec.is_dbcs()) {
                return Err(Kind::UnsupportedCapability.into());
            }
        }
        LocatorKind::Dbclob => {}
    }
    let codec = StrictCodec::new(ccsid).map_err(|_| Kind::UnsupportedCcsid)?;
    if kind == LocatorKind::Dbclob && !codec.is_utf16() {
        return Err(Kind::UnsupportedCapability.into());
    }
    work.charge(u64::try_from(body.len()).map_err(|_| Kind::Overflow)?)?;
    codec.decoded_len(body).map_err(|error| match error {
        StrictError::Unsupported => Kind::UnsupportedCcsid,
        StrictError::Overflow => Kind::Overflow,
        _ => Kind::InvalidValue,
    })?;
    Ok(())
}

fn inspect_ack(
    diagnostics: &DiagnosticReply,
    work: &mut OperationWork<'_>,
) -> std::result::Result<(), DatabaseFailureCause> {
    let local = DatabaseFailureCause::Local;
    let envelope = diagnostics.envelope();
    work.charge(u64::try_from(envelope.parameter_count()).map_err(|_| local(Kind::Overflow))?)
        .map_err(|error| local(error.kind()))?;
    if envelope
        .parameters()
        .any(|parameter| !matches!(parameter.code_point(), 0x3801..=0x3803 | 0x3807))
    {
        return Err(local(Kind::UnsupportedCapability));
    }
    execute::validate_semantics(diagnostics, false, work)
}
