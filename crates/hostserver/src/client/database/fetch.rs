//! Fetch and next-result operations retain the actual execution counter and paid envelopes.
//! ACS JDServerRowCache.fetch / AS400JDBCStatement.getMoreResults supply the distinct status and
//! request rules (20261117-native-hostserver-database research F18/F19/F66). End is not remote close;
//! a final DATA block is admitted before terminal state, and no automatic fetch/retry hides zero rows.
use super::{
    CursorAttributes, Database, DatabaseFailure, DatabaseFailureCause, DatabaseOptions,
    DatabaseStage, Deadline, ExecutionToken, OutputLobToken, ResultToken,
    exchange::{self, StatementReplyPolicy},
    execute::{self, column_index, inspect_cursor},
    local_failure,
    registry::{CursorOperationGuard, locators::OutputLocators},
};
use crate::{
    client::{Delivery, Phase, connection::FramedConnection},
    database::{
        cell::SqlCell,
        diagnostic::{DiagnosticRef, DiagnosticReply, SqlcaShape},
        error::{DatabaseErrorKind as Kind, Result},
        format::{MetadataContext, MetadataReply, TemporalPolicy},
        limits::{OperationWork, RetainedLedger, RetentionLease, WorkBudget},
        request::{Blocking, StatementRequest},
        row::{LocatorState, RowBatch, RowCellRef},
        wire::OwnedRequest,
    },
};
use std::{fmt, mem::size_of, num::NonZeroU32};

/// Fetch status never replaces the rows accompanying its reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchState {
    More,
    End,
    CursorClosed,
}
/// A LOB handle only appears here after its result has admitted the whole fetched batch.
pub enum ResultCell<'a> {
    Scalar(&'a SqlCell),
    Lob(&'a OutputLobToken),
    UnavailableLocator(LocatorState),
}
/// An owned bounded reply. Retaining it continues to consume this Database's retention budget.
pub struct FetchBatch {
    rows: Option<RowBatch>,
    locators: Option<OutputLocators>,
    diagnostics: DiagnosticReply,
    state: FetchState,
    _lease: RetentionLease,
}
impl FetchBatch {
    /// Borrow DATA with its actual physical blocks; None preserves an explicit NoData column layout.
    pub fn rows(&self) -> Option<&RowBatch> {
        self.rows.as_ref()
    }
    /// Borrow the decoded cell or the private capability admitted for its row and column.
    pub fn cell(&self, row: usize, column: usize) -> Option<ResultCell<'_>> {
        let decoded = self.rows.as_ref()?.row(row)?.cell(column)?;
        Some(match decoded {
            RowCellRef::Scalar(cell) => ResultCell::Scalar(cell),
            RowCellRef::Locator { state, .. } => match self
                .locators
                .as_ref()
                .and_then(|locators| locators.get(row, column))
            {
                Some(token) => ResultCell::Lob(token),
                None => ResultCell::UnavailableLocator(state),
            },
        })
    }
    /// Count every retained DATA row, including rows in a terminal reply.
    pub fn row_count(&self) -> usize {
        self.rows.as_ref().map_or(0, RowBatch::row_count)
    }
    /// Inspect More, End requiring explicit close, or confirmed remote CursorClosed.
    pub const fn state(&self) -> FetchState {
        self.state
    }
    /// Borrow the complete charged diagnostics explicitly.
    pub fn diagnostics(&self) -> &DiagnosticReply {
        &self.diagnostics
    }
}
/// Safely decoded rows remain inspectable even if final status/deadline validation closes the socket.
pub struct FetchFailure {
    failure: DatabaseFailure,
    rows: Option<RowBatch>,
    _lease: RetentionLease,
}
impl FetchFailure {
    /// Inspect fixed failure, delivery, local close and remote-cleanup uncertainty.
    pub fn failure(&self) -> &DatabaseFailure {
        &self.failure
    }
    /// Borrow already admitted rows without manufacturing a successful fetch status.
    pub fn rows(&self) -> Option<&RowBatch> {
        self.rows.as_ref()
    }
    pub(super) fn into_failure(self) -> DatabaseFailure {
        self.failure
    }
}
/// A subsequent CALL result owns its new local capability and exact open diagnostics.
pub struct NextResult {
    current: ResultToken,
    diagnostics: DiagnosticReply,
    attributes: Option<CursorAttributes>,
    _lease: RetentionLease,
}
impl NextResult {
    /// Borrow this result's capability under the original execution.
    pub fn current_result(&self) -> &ResultToken {
        &self.current
    }
    /// Borrow its ordered SQL diagnostics explicitly.
    pub fn diagnostics(&self) -> &DiagnosticReply {
        &self.diagnostics
    }
    /// Missing/empty optional cursor attributes stay unknown.
    pub const fn cursor_attributes(&self) -> Option<CursorAttributes> {
        self.attributes
    }
}
struct CursorOwner<'db> {
    framed: &'db mut FramedConnection,
    guard: CursorOperationGuard<'db>,
    session: &'db mut WorkBudget,
    ledger: &'db RetainedLedger,
    options: &'db DatabaseOptions,
    server_ccsid: u16,
}
impl Drop for CursorOwner<'_> {
    fn drop(&mut self) {
        if self.guard.needs_close() {
            self.framed.abort();
        }
    }
}
/// Preencoded fetch; unrun Drop returns its unchanged resource and the same accumulated counter.
pub struct PendingFetch<'db> {
    epoch: Option<super::gate::OperationEpochGuard>,
    owner: CursorOwner<'db>,
    request: Option<OwnedRequest>,
    requested: usize,
    _lease: Option<RetentionLease>,
}
macro_rules! redacted { ($($ty:ty),*) => { $(impl fmt::Debug for $ty { fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result { f.write_str(concat!(stringify!($ty)," { redacted }")) } })* }; }
redacted!(FetchBatch, FetchFailure, NextResult, PendingFetch<'_>);
impl fmt::Display for FetchFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.failure, f)
    }
}
impl std::error::Error for FetchFailure {}

impl Database {
    /// Validate identity, live/non-EOF state and remaining cumulative rows before encoding a fetch.
    pub fn start_fetch<'db>(
        &'db mut self,
        result: &'db ResultToken,
        rows: NonZeroU32,
    ) -> std::result::Result<PendingFetch<'db>, DatabaseFailure> {
        self.ensure_available(DatabaseStage::FetchInput)?;
        let Self {
            cancel_target,
            framed,
            registry,
            session,
            attributes,
            ledger,
            options,
            ..
        } = self;
        let server_ccsid = attributes
            .record(0)
            .expect("open confirms final attributes")
            .server_ccsid();
        let admission = registry.pending_fetch(session, result, |resources, operation| {
            let target = resources.fetch_target(result, rows.get(), operation)?;
            let blocking = Blocking::new(rows.get(), operation.work())?;
            let request =
                StatementRequest::fetch(target, blocking).encode_owned(ledger, operation.work())?;
            let request =
                exchange::physical_request(request, options.compression(), operation.work())?;
            operation.work().charge(
                u64::try_from(
                    size_of::<PendingFetch<'_>>()
                        + size_of::<FetchBatch>()
                        + size_of::<FetchFailure>(),
                )
                .map_err(|_| Kind::Overflow)?,
            )?;
            let lease = ledger.lease(
                size_of::<PendingFetch<'_>>() + size_of::<FetchBatch>() + size_of::<FetchFailure>(),
                1,
            )?;
            let epoch = cancel_target
                .as_ref()
                .map(|target| target.reserve(ledger, operation.work()))
                .transpose()?;
            Ok((request, lease, epoch))
        });
        let (guard, (request, lease, epoch)) = match admission {
            Ok(value) => value,
            Err(error) => {
                return Err(input_failure(
                    framed,
                    error.kind(),
                    DatabaseStage::FetchInput,
                ));
            }
        };
        Ok(PendingFetch {
            epoch,
            owner: CursorOwner {
                framed,
                guard,
                session,
                ledger,
                options,
                server_ccsid,
            },
            request: Some(request),
            requested: rows.get() as usize,
            _lease: Some(lease),
        })
    }
    /// Open only after the previous result was explicitly acknowledged and reclaimed.
    /// A known exhausted total returns None without I/O and makes the old execution token stale.
    pub async fn next_result(
        &mut self,
        execution: &ExecutionToken,
        deadline: Deadline,
    ) -> std::result::Result<Option<NextResult>, DatabaseFailure> {
        self.ensure_available(DatabaseStage::NextResult)?;
        let Self {
            framed,
            registry,
            session,
            attributes,
            ledger,
            options,
            ..
        } = self;
        let attributes = attributes
            .record(0)
            .expect("open confirms final attributes");
        let server_ccsid = attributes.server_ccsid();
        let version = attributes.vrm();
        let cursor_attributes =
            (version.version, version.release, version.modification) >= (6, 1, 0);
        let admission = registry.pending_next(session, execution, |resources, operation| {
            let target = resources.next_target(execution, operation)?;
            let payload = match target {
                Some(target) => {
                    let request = exchange::physical_request(
                        StatementRequest::next_result(target, cursor_attributes)
                            .encode_owned(ledger, operation.work())?,
                        options.compression(),
                        operation.work(),
                    )?;
                    operation.work().charge(
                        u64::try_from(size_of::<NextResult>()).map_err(|_| Kind::Overflow)?,
                    )?;
                    Some((request, ledger.lease(size_of::<NextResult>(), 1)?))
                }
                None => None,
            };
            Ok(payload)
        });
        let (guard, payload) = match admission {
            Ok(value) => value,
            Err(error) => {
                return Err(input_failure(
                    framed,
                    error.kind(),
                    DatabaseStage::NextResult,
                ));
            }
        };
        let Some((request, lease)) = payload else {
            if let Err(error) = deadline
                .absolute()
                .check(Phase::DatabaseExchange, Delivery::NotSent)
            {
                framed.abort();
                return Err(DatabaseFailure::transport(
                    error,
                    DatabaseStage::NextResult,
                    0,
                ));
            }
            guard
                .finish_exhausted(session)
                .map_err(|error| input_failure(framed, error.kind(), DatabaseStage::NextResult))?;
            return Ok(None);
        };
        let mut owner = CursorOwner {
            framed,
            guard,
            session,
            ledger,
            options,
            server_ccsid,
        };
        if let Err(error) = owner.guard.next_attempted(owner.session) {
            return Err(if owner.guard.needs_close() {
                local_failure(
                    error.kind(),
                    DatabaseStage::NextResult,
                    Delivery::NotSent,
                    0,
                )
            } else {
                input_failure(owner.framed, error.kind(), DatabaseStage::NextResult)
            });
        }
        let policy = policy(&owner, deadline, DatabaseStage::NextResult);
        let mut diagnostics = None;
        let result = async {
            let (exchange, metadata, index, attributes) = {
                let mut operation = owner.guard.operation(owner.session).map_err(|error| {
                    local_failure(error.kind(), policy.stage, Delivery::NotSent, 0)
                })?;
                let exchange = owner
                    .framed
                    .begin_database(
                        request,
                        operation.work(),
                        deadline.absolute(),
                        Phase::DatabaseExchange,
                    )
                    .await
                    .map_err(|error| {
                        exchange::failure(error, policy.stage, Delivery::NotSent, 0)
                    })?;
                let reply = exchange::execution_reply(
                    exchange,
                    policy,
                    false,
                    owner.ledger,
                    operation.work(),
                )
                .await?;
                diagnostics = Some(reply.diagnostics);
                let diagnostics = diagnostics
                    .as_ref()
                    .expect("stored next-result diagnostics");
                let metadata = MetadataReply::parse(
                    diagnostics
                        .envelope()
                        .try_share(operation.work())
                        .map_err(|error| {
                            local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
                        })?,
                    MetadataContext {
                        server_ccsid: owner.server_ccsid,
                        temporal: TemporalPolicy::Iso,
                    },
                    operation.work(),
                )
                .map_err(|error| {
                    local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
                })?;
                operation
                    .work()
                    .charge(
                        u64::try_from(diagnostics.envelope().parameter_count()).map_err(|_| {
                            local_failure(Kind::Overflow, policy.stage, Delivery::ReplyReceived, 0)
                        })?,
                    )
                    .map_err(|error| {
                        local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
                    })?;
                if diagnostics
                    .envelope()
                    .parameters()
                    .any(|cp| matches!(cp.code_point(), 0x3808 | 0x380d | 0x3813 | 0x3806 | 0x380e))
                {
                    return Err(local_failure(
                        Kind::UnsupportedCapability,
                        policy.stage,
                        Delivery::ReplyReceived,
                        0,
                    ));
                }
                let index = column_index(&metadata, operation.work()).map_err(|error| {
                    local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
                })?;
                execute::validate_semantics(diagnostics, true, operation.work())
                    .map_err(|cause| execute::business_failure(cause, policy.stage, 0))?;
                let index = index.ok_or_else(|| {
                    local_failure(
                        Kind::UnsupportedCapability,
                        policy.stage,
                        Delivery::ReplyReceived,
                        0,
                    )
                })?;
                if !matches!(
                    metadata.record(index),
                    Some(crate::database::format::MetadataRecordRef::Descriptors(_))
                ) {
                    return Err(local_failure(
                        Kind::UnsupportedCapability,
                        policy.stage,
                        Delivery::ReplyReceived,
                        0,
                    ));
                }
                let attributes = inspect_cursor(diagnostics, operation.work())
                    .map_err(|error| {
                        local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
                    })?
                    .flatten();
                (reply.exchange, metadata, index, attributes)
            };
            owner
                .guard
                .next_created(owner.session, &metadata, index)
                .map_err(|error| {
                    local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
                })?;
            finish(exchange, policy)?;
            let current = owner.guard.publish_next(metadata, index).map_err(|error| {
                local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
            })?;
            Ok((current, attributes))
        }
        .await;
        match result {
            Ok((current, attributes)) => Ok(Some(NextResult {
                current,
                diagnostics: diagnostics.expect("successful next open owns diagnostics"),
                attributes,
                _lease: lease,
            })),
            Err(failure) => Err(attach(failure, diagnostics)),
        }
    }
    /// Borrow the actual full result format owner, preserving absent/NoData/valid-zero distinctions.
    pub fn result_metadata(&self, result: &ResultToken) -> Result<Option<&MetadataReply>> {
        self.registry.resources.result_metadata(result)
    }
}
impl PendingFetch<'_> {
    /// Issue the authenticated cancellation authority once for this operation.
    pub fn cancel_ticket(&mut self) -> Result<super::CancelTicket> {
        self.epoch
            .as_mut()
            .ok_or(Kind::UnsupportedCapability)?
            .issue()
    }

    /// Run one bounded request with the original absolute deadline and actual execution counter.
    #[allow(
        clippy::result_large_err,
        reason = "return admitted diagnostics and rows without allocating on failure"
    )]
    pub async fn run(
        mut self,
        deadline: Deadline,
    ) -> std::result::Result<FetchBatch, FetchFailure> {
        let epoch = self.epoch.take();
        let gate = epoch
            .as_ref()
            .map(super::gate::OperationEpochGuard::dispatch_gate);
        let (outcome, poisoned) =
            super::gate::run(epoch, self.run_inner(deadline, gate.as_deref())).await;
        if poisoned {
            self.owner.framed.abort();
        }
        outcome
    }

    #[allow(
        clippy::result_large_err,
        reason = "return diagnostics owned by the operation"
    )]
    async fn run_inner(
        &mut self,
        deadline: Deadline,
        gate: Option<&super::gate::OperationGate>,
    ) -> std::result::Result<FetchBatch, FetchFailure> {
        let admit = || super::gate::OperationGate::admit_target_write(gate);
        let policy = policy(&self.owner, deadline, DatabaseStage::Fetch);
        let mut diagnostics = None;
        let result = async {
            self.owner
                .guard
                .mark_wire_attempt()
                .map_err(|error| local_failure(error.kind(), policy.stage, Delivery::NotSent, 0))?;
            let (exchange, envelope, has_real_data) = {
                let mut operation =
                    self.owner
                        .guard
                        .operation(self.owner.session)
                        .map_err(|error| {
                            local_failure(error.kind(), policy.stage, Delivery::NotSent, 0)
                        })?;
                let request = self
                    .request
                    .take()
                    .expect("Pending fetch owns its encoded request");
                let exchange = self
                    .owner
                    .framed
                    .begin_database_with_write_admission(
                        request,
                        operation.work(),
                        deadline.absolute(),
                        Phase::DatabaseExchange,
                        admit,
                    )
                    .await
                    .map_err(|error| {
                        exchange::failure(error, policy.stage, Delivery::NotSent, 0)
                    })?;
                let reply = exchange::execution_reply(
                    exchange,
                    policy,
                    false,
                    self.owner.ledger,
                    operation.work(),
                )
                .await?;
                diagnostics = Some(reply.diagnostics);
                let diagnostics = diagnostics.as_ref().expect("stored fetch diagnostics");
                operation
                    .work()
                    .charge(
                        u64::try_from(diagnostics.envelope().parameter_count()).map_err(|_| {
                            local_failure(Kind::Overflow, policy.stage, Delivery::ReplyReceived, 0)
                        })?,
                    )
                    .map_err(|error| {
                        local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
                    })?;
                let mut has_real_data = false;
                for cp in diagnostics.envelope().parameters() {
                    if !matches!(cp.code_point(), 0x3801..=0x3803 | 0x3807 | 0x3806 | 0x380e) {
                        return Err(local_failure(
                            Kind::UnsupportedCapability,
                            policy.stage,
                            Delivery::ReplyReceived,
                            0,
                        ));
                    }
                    has_real_data |=
                        matches!(cp.code_point(), 0x3806 | 0x380e) && !cp.expose().is_empty();
                }
                let envelope =
                    diagnostics
                        .envelope()
                        .try_share(operation.work())
                        .map_err(|error| {
                            local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
                        })?;
                (reply.exchange, envelope, has_real_data)
            };
            self.owner
                .guard
                .decode_fetch_rows(self.owner.session, envelope, self.requested)
                .map_err(|error| {
                    local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
                })?;
            let state = {
                let mut operation =
                    self.owner
                        .guard
                        .operation(self.owner.session)
                        .map_err(|error| {
                            local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
                        })?;
                fetch_state(
                    diagnostics.as_ref().expect("stored fetch diagnostics"),
                    has_real_data,
                    operation.work(),
                )?
            };
            if state != FetchState::CursorClosed {
                self.owner
                    .guard
                    .stage_fetch_locators(self.owner.session)
                    .map_err(|error| {
                        local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
                    })?;
            }
            self.owner
                .guard
                .fetched(self.owner.session, state)
                .map_err(|error| {
                    local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
                })?;
            finish(exchange, policy)?;
            let locators = self.owner.guard.settle_fetch().map_err(|error| {
                local_failure(error.kind(), policy.stage, Delivery::ReplyReceived, 0)
            })?;
            Ok((state, locators))
        }
        .await;
        let rows = self.owner.guard.take_fetch_rows();
        let lease = self._lease.take().expect("precharged fetch result owner");
        match result {
            Ok((state, locators)) => Ok(FetchBatch {
                rows,
                locators,
                diagnostics: diagnostics.expect("complete fetch diagnostic owner"),
                state,
                _lease: lease,
            }),
            Err(failure) => Err(FetchFailure {
                failure: attach(failure, diagnostics),
                rows,
                _lease: lease,
            }),
        }
    }
}
fn policy(
    owner: &CursorOwner<'_>,
    deadline: Deadline,
    stage: DatabaseStage,
) -> StatementReplyPolicy {
    StatementReplyPolicy {
        deadline: deadline.absolute(),
        compression: owner.options.compression(),
        server_ccsid: owner.server_ccsid,
        stage,
        completed: 0,
        prepare: false,
    }
}
fn finish(
    exchange: crate::client::connection::Exchange<'_>,
    policy: StatementReplyPolicy,
) -> std::result::Result<(), DatabaseFailure> {
    policy
        .deadline
        .check(Phase::DatabaseExchange, Delivery::ReplyReceived)
        .map_err(|error| DatabaseFailure::transport(error, policy.stage, 0))?;
    exchange
        .finish()
        .map_err(|error| DatabaseFailure::transport(error, policy.stage, 0))
}
fn attach(failure: DatabaseFailure, diagnostics: Option<DiagnosticReply>) -> DatabaseFailure {
    if failure.diagnostics().is_some() || failure.uninterpreted_reply().is_some() {
        failure
    } else {
        failure.with_diagnostics(diagnostics)
    }
}
fn input_failure(
    framed: &mut FramedConnection,
    kind: Kind,
    stage: DatabaseStage,
) -> DatabaseFailure {
    if matches!(
        kind,
        Kind::Closed | Kind::Internal | Kind::Overflow | Kind::UnexpectedReply
    ) {
        framed.abort();
        local_failure(kind, stage, Delivery::NotSent, 0)
    } else {
        DatabaseFailure::cursor_input(kind, stage)
    }
}
fn fetch_state(
    diagnostics: &DiagnosticReply,
    has_real_data: bool,
    work: &mut OperationWork<'_>,
) -> std::result::Result<FetchState, DatabaseFailure> {
    let stage = DatabaseStage::Fetch;
    work.charge(
        u64::try_from(diagnostics.record_count())
            .map_err(|_| local_failure(Kind::Overflow, stage, Delivery::ReplyReceived, 0))?,
    )
    .map_err(|error| local_failure(error.kind(), stage, Delivery::ReplyReceived, 0))?;
    for index in 0..diagnostics.record_count() {
        if let Some(DiagnosticRef::Sqlca(sqlca)) = diagnostics.record(index) {
            if sqlca.shape() == SqlcaShape::UnsupportedShort {
                return Err(local_failure(
                    Kind::UnsupportedCapability,
                    stage,
                    Delivery::ReplyReceived,
                    0,
                ));
            }
            if sqlca.sql_code().is_some_and(|code| code < 0) {
                return Err(execute::business_failure(
                    if diagnostics.error_class() == 7 && diagnostics.return_code() < 0 {
                        DatabaseFailureCause::SqlRejected
                    } else {
                        DatabaseFailureCause::UnclassifiedSql
                    },
                    stage,
                    0,
                ));
            }
        }
    }
    let state = match (diagnostics.error_class(), diagnostics.return_code()) {
        (1, 100) | (2, 701) => FetchState::End,
        (2, 700) => FetchState::CursorClosed,
        (0, 0) => {
            if has_real_data {
                FetchState::More
            } else {
                FetchState::End
            }
        }
        _ => {
            execute::validate_semantics(diagnostics, true, work)
                .map_err(|cause| execute::business_failure(cause, stage, 0))?;
            if has_real_data {
                FetchState::More
            } else {
                FetchState::End
            }
        }
    };
    Ok(state)
}
