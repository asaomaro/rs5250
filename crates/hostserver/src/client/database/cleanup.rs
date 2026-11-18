//! Ordered explicit cleanup keeps caller-token lifetime separate from remote ownership.
//! ACS JDCursor.close, PreparedStatementImpl.close and Statement.close facts are recorded in
//! 20261117-native-hostserver-database research F19/F37. Native acknowledgements remain mandatory;
//! cancellation or a failed step never initiates another cleanup connection or retries deletion.
use super::{
    Database, DatabaseFailure, DatabaseFailureCause, DatabaseStage, Deadline, LobTokenRef,
    RemoteCleanup, ResultToken, StatementToken,
    exchange::{self, StatementReplyPolicy},
    execute,
    lob::validate_lob_ack_parameters,
    local_failure,
    registry::{CleanupGuard, CleanupPlan, CleanupSelection},
};
use crate::{
    client::{Delivery, Phase, connection::FramedConnection},
    database::{
        diagnostic::{DiagnosticRef, DiagnosticReply, SqlcaShape},
        error::DatabaseErrorKind as Kind,
        limits::{OperationWork, RetainedLedger, WorkBudget},
    },
};
use std::fmt;

/// One remote cleanup owner; KnownGone cursor receipts do not create a new acknowledgement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupKind {
    Locator,
    Cursor,
    Descriptor,
    ParameterBlock,
    StoredResults,
}
impl CleanupKind {
    pub(super) const fn stage(self) -> DatabaseStage {
        match self {
            Self::Locator => DatabaseStage::LobFree,
            Self::Cursor => DatabaseStage::CloseCursor,
            Self::Descriptor => DatabaseStage::CloseDescriptor,
            Self::ParameterBlock => DatabaseStage::DeleteParameterBlock,
            Self::StoredResults => DatabaseStage::DeleteStoredResults,
        }
    }
}
/// Pending identifies the failing/unattempted part of a partial cleanup receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupStepState {
    Pending,
    Acknowledged,
    KnownGone,
}
/// Each receipt borrows its paid diagnostic owner; no resource IDs or host text are implicit.
pub struct CleanupStepRef<'a> {
    pub kind: CleanupKind,
    pub state: CleanupStepState,
    pub diagnostics: Option<&'a DiagnosticReply>,
}
/// Local releases occur only after every selected remote cleanup step is verified.
pub struct CleanupReport {
    pub(super) plan: CleanupPlan,
}
impl CleanupReport {
    /// Count planned remote owners, including KnownGone cursors requiring no new request.
    pub fn step_count(&self) -> usize {
        self.plan.len()
    }
    /// Borrow ordered per-owner evidence explicitly.
    pub fn step(&self, index: usize) -> Option<CleanupStepRef<'_>> {
        self.plan.receipt(index)
    }
    /// Count affirmative cleanup acknowledgments. KnownGone evidence is available per step.
    pub fn acknowledged_exchanges(&self) -> u32 {
        self.plan.acknowledged()
    }
    /// Count locally released result, execution and statement owners respectively.
    pub fn released(&self) -> (usize, usize, usize) {
        self.plan.released()
    }
    /// Count locator slots released by this complete plan.
    pub fn released_locators(&self) -> usize {
        self.plan.released_locators()
    }
}
/// Earlier acknowledgements remain owned when a later cleanup step closes the conversation.
pub struct CleanupFailure {
    failure: DatabaseFailure,
    partial: Option<CleanupReport>,
}
impl CleanupFailure {
    /// Inspect fixed classification, last delivery and independent remote-cleanup uncertainty.
    pub fn failure(&self) -> &DatabaseFailure {
        &self.failure
    }
    /// Borrow the bounded partial receipt; None means preflight never admitted a plan.
    pub fn partial(&self) -> Option<&CleanupReport> {
        self.partial.as_ref()
    }
}
/// EndJob/shutdown establishes only local closure; remote job termination has no acknowledgement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalCloseOutcome {
    delivery: Delivery,
}
impl LocalCloseOutcome {
    /// Inspect EndJob delivery; an already closed owner has NotSent and sends no new frame.
    pub const fn delivery(self) -> Delivery {
        self.delivery
    }
    /// Local closure is established on successful return.
    pub const fn local_closed(self) -> bool {
        true
    }
    /// EndJob has no remote acknowledgement.
    pub const fn remote(self) -> RemoteCleanup {
        RemoteCleanup::Unknown
    }
}
impl fmt::Debug for CleanupReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CleanupReport { redacted }")
    }
}
impl fmt::Debug for CleanupFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.failure, f)
    }
}
impl fmt::Display for CleanupFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.failure, f)
    }
}
impl std::error::Error for CleanupFailure {}

impl Database {
    /// Release exactly this locator. Its parent remains available for its other resources.
    #[allow(
        clippy::result_large_err,
        reason = "return acquired cleanup evidence without allocating on failure"
    )]
    pub async fn free_lob(
        &mut self,
        locator: LobTokenRef<'_>,
        deadline: Deadline,
    ) -> Result<CleanupReport, CleanupFailure> {
        self.cleanup(CleanupSelection::Locator(locator), deadline)
            .await
    }

    /// Close one cursor, preserving known remaining CALL results; Query execution is locally retired.
    #[allow(
        clippy::result_large_err,
        reason = "return acquired cleanup evidence without allocating on failure"
    )]
    pub async fn close_result(
        &mut self,
        result: &ResultToken,
        deadline: Deadline,
    ) -> Result<CleanupReport, CleanupFailure> {
        self.cleanup(CleanupSelection::Result(result), deadline)
            .await
    }
    /// Close current children, created descriptor, RPB and stored results before releasing the ID.
    #[allow(
        clippy::result_large_err,
        reason = "return acquired cleanup evidence without allocating on failure"
    )]
    pub async fn close_statement(
        &mut self,
        statement: &StatementToken,
        deadline: Deadline,
    ) -> Result<CleanupReport, CleanupFailure> {
        self.cleanup(CleanupSelection::Statement(statement), deadline)
            .await
    }
    /// Close all registry owners, including those whose caller capabilities have been dropped.
    #[allow(
        clippy::result_large_err,
        reason = "return acquired cleanup evidence without allocating on failure"
    )]
    pub async fn close_all(&mut self, deadline: Deadline) -> Result<CleanupReport, CleanupFailure> {
        self.cleanup(CleanupSelection::All, deadline).await
    }
    /// Consume this owner for bounded EndJob/local shutdown; cleanup and transactions remain explicit.
    pub async fn close(mut self, deadline: Deadline) -> Result<LocalCloseOutcome, DatabaseFailure> {
        if !self.framed.is_open() {
            return Ok(LocalCloseOutcome {
                delivery: Delivery::NotSent,
            });
        }
        match self
            .framed
            .close(
                Some(crate::handshake::CloseService::Database),
                deadline.absolute(),
            )
            .await
        {
            Ok(()) => Ok(LocalCloseOutcome {
                delivery: Delivery::PossiblySent,
            }),
            Err(error) => {
                self.framed.abort();
                Err(DatabaseFailure::transport(
                    error,
                    DatabaseStage::LocalClose,
                    0,
                ))
            }
        }
    }
    #[allow(
        clippy::result_large_err,
        reason = "return acquired cleanup evidence without allocating on failure"
    )]
    async fn cleanup(
        &mut self,
        selection: CleanupSelection<'_>,
        deadline: Deadline,
    ) -> Result<CleanupReport, CleanupFailure> {
        let Self {
            framed,
            registry,
            session,
            ledger,
            attributes,
            options,
            ..
        } = self;
        if !framed.is_open() {
            return Err(CleanupFailure {
                failure: local_failure(
                    Kind::Closed,
                    DatabaseStage::CleanupInput,
                    Delivery::NotSent,
                    0,
                ),
                partial: None,
            });
        }
        let server = attributes
            .record(0)
            .expect("open confirms server attributes");
        let vrm = server.vrm();
        // JDLobLocator.free uses the database conversation's confirmed VRM (research F15).
        let free_supported = (vrm.version, vrm.release) >= (6, 1);
        let guard = match registry.cleanup(session, selection, options, free_supported) {
            Ok(guard) => guard,
            Err(error) => {
                return Err(CleanupFailure {
                    failure: input_failure(framed, error.kind()),
                    partial: None,
                });
            }
        };
        let server_ccsid = server.server_ccsid();
        let mut owner = CleanupOwner {
            framed,
            guard,
            session,
            ledger,
        };
        let mut completed = 0;
        let mut failing = None;
        let result: Result<(), DatabaseFailure> = async {
            for index in 0..owner.guard.len() {
                if owner.guard.known_gone(index) {
                    owner.guard.record_known_gone(index).map_err(|error| {
                        local_failure(
                            error.kind(),
                            DatabaseStage::CloseCursor,
                            Delivery::NotSent,
                            completed,
                        )
                    })?;
                    continue;
                }
                let kind = owner.guard.kind(index);
                let stage = kind.stage();
                let parent_closed = owner.guard.locator_parent_closed(index);
                failing = Some(index);
                owner.guard.attempt(index).map_err(|error| {
                    local_failure(error.kind(), stage, Delivery::NotSent, completed)
                })?;
                let (reply, gone) = {
                    let request = owner.guard.take_request(index);
                    let mut operation = owner.guard.operation(owner.session).map_err(|error| {
                        local_failure(error.kind(), stage, Delivery::NotSent, completed)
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
                            exchange::failure(error, stage, Delivery::NotSent, completed)
                        })?;
                    let policy = StatementReplyPolicy {
                        deadline: deadline.absolute(),
                        compression: options.compression(),
                        server_ccsid,
                        stage,
                        completed,
                        prepare: false,
                    };
                    if kind == CleanupKind::Locator {
                        let reply = exchange::receive_diagnostic_reply(
                            exchange,
                            policy,
                            owner.ledger,
                            operation.work(),
                        )
                        .await?;
                        match inspect_locator_free(
                            &reply.diagnostics,
                            parent_closed,
                            operation.work(),
                        ) {
                            Ok(gone) => (reply, gone),
                            Err(cause) => {
                                return Err(execute::business_failure(cause, stage, completed)
                                    .with_diagnostics(Some(reply.diagnostics)));
                            }
                        }
                    } else {
                        (
                            exchange::statement_reply(
                                exchange,
                                policy,
                                owner.ledger,
                                operation.work(),
                            )
                            .await?,
                            false,
                        )
                    }
                };
                owner.guard.store_diagnostics(index, reply.diagnostics);
                owner.guard.admit_reply(index, gone).map_err(|error| {
                    local_failure(error.kind(), stage, Delivery::ReplyReceived, completed)
                })?;
                deadline
                    .absolute()
                    .check(Phase::DatabaseExchange, Delivery::ReplyReceived)
                    .map_err(|error| DatabaseFailure::transport(error, stage, completed))?;
                reply
                    .exchange
                    .finish()
                    .map_err(|error| DatabaseFailure::transport(error, stage, completed))?;
                owner.guard.finish_step(index).map_err(|error| {
                    local_failure(error.kind(), stage, Delivery::ReplyReceived, completed)
                })?;
                completed += 1;
            }
            deadline
                .absolute()
                .check(
                    Phase::DatabaseExchange,
                    if completed == 0 {
                        Delivery::NotSent
                    } else {
                        Delivery::ReplyReceived
                    },
                )
                .map_err(|error| {
                    DatabaseFailure::transport(error, DatabaseStage::CleanupInput, completed)
                })?;
            owner.guard.commit().map_err(|error| {
                local_failure(
                    error.kind(),
                    DatabaseStage::CleanupInput,
                    if completed == 0 {
                        Delivery::NotSent
                    } else {
                        Delivery::ReplyReceived
                    },
                    completed,
                )
            })?;
            Ok(())
        }
        .await;
        match result {
            Ok(()) => Ok(CleanupReport {
                plan: owner.guard.take_plan(),
            }),
            Err(mut failure) => {
                if failure.diagnostics().is_none()
                    && failure.uninterpreted_reply().is_none()
                    && let Some(index) = failing
                {
                    failure = failure.with_diagnostics(owner.guard.take_diagnostics(index));
                }
                owner.framed.abort();
                Err(CleanupFailure {
                    failure,
                    partial: Some(CleanupReport {
                        plan: owner.guard.take_plan(),
                    }),
                })
            }
        }
    }
}

fn inspect_locator_free(
    diagnostics: &DiagnosticReply,
    parent_closed: bool,
    work: &mut OperationWork<'_>,
) -> Result<bool, DatabaseFailureCause> {
    validate_lob_ack_parameters(diagnostics, work)?;
    // F30 observed this exact answer for a previously closed output result. A live
    // parent, missing parent, or another rejection does not supply that evidence.
    if parent_closed && (diagnostics.error_class(), diagnostics.return_code()) == (2, -816) {
        let local = DatabaseFailureCause::Local;
        work.charge(u64::try_from(diagnostics.record_count()).map_err(|_| local(Kind::Overflow))?)
            .map_err(|error| local(error.kind()))?;
        for index in 0..diagnostics.record_count() {
            if let Some(DiagnosticRef::Sqlca(sqlca)) = diagnostics.record(index)
                && (sqlca.shape() != SqlcaShape::Full || sqlca.sql_code() != Some(-816))
            {
                return Err(local(Kind::UnexpectedReply));
            }
        }
        return Ok(true);
    }
    execute::validate_semantics(diagnostics, false, work)?;
    Ok(false)
}
struct CleanupOwner<'a> {
    framed: &'a mut FramedConnection,
    guard: CleanupGuard<'a>,
    session: &'a mut WorkBudget,
    ledger: &'a RetainedLedger,
}
impl Drop for CleanupOwner<'_> {
    fn drop(&mut self) {
        if self.guard.needs_close() {
            self.framed.abort();
        }
    }
}
fn input_failure(framed: &mut FramedConnection, kind: Kind) -> DatabaseFailure {
    if matches!(
        kind,
        Kind::Closed | Kind::Internal | Kind::Overflow | Kind::UnexpectedReply
    ) {
        framed.abort();
        local_failure(kind, DatabaseStage::CleanupInput, Delivery::NotSent, 0)
    } else {
        DatabaseFailure::cursor_input(kind, DatabaseStage::CleanupInput)
    }
}
