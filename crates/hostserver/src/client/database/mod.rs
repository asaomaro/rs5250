//! Database admission policy; socket negotiation and resource operations are added by their owners.
mod cancel;
mod cleanup;
mod error;
pub(super) mod exchange;
mod execute;
mod fetch;
mod gate;
mod lob;
#[cfg(test)]
mod lob_tests;
mod options;
mod plan;
mod registry;
mod result;
mod statement;
mod transaction;
#[cfg(test)]
mod transaction_tests;
mod workflow;

pub use cancel::{CancelFailure, CancelOutcome, CancelReceipt, ControlCloseOutcome};
pub use cleanup::{
    CleanupFailure, CleanupKind, CleanupReport, CleanupStepRef, CleanupStepState, LocalCloseOutcome,
};
pub use error::{
    BusinessCompletion, CleanupOutcome, ConversationState, DatabaseFailure, DatabaseFailureCause,
    DatabaseStage, RemoteCleanup,
};
pub use execute::{
    CursorAttributes, Execution, ExecutionFailure, ExecutionOutcome, OutputParameters,
    PartialExecution, PendingOperation, StatementBinding, UpdateCount,
};
pub use fetch::{FetchBatch, FetchFailure, FetchState, NextResult, PendingFetch, ResultCell};
pub use gate::CancelTicket;
pub use lob::{
    InputLobToken, LobLengthResult, LobReadResult, LobTextChunk, LobTokenRef, LobWriteFailure,
    LobWriteResult, OutputLobToken, TextReader,
};
pub use options::{DatabaseOptions, TransactionOptions};
pub use plan::{
    CapturedPlan, MonitorRecord, PLAN_CACHE_AUTH_SQLCODE, PLAN_CACHE_AUTH_SQLSTATE,
    PlanCacheOutcome, PlanCleanup, PlanDetail, PlanFailure, PlanNode, PlanSummary,
    PlanUnavailableReason, build_plan_detail, capture_self_plan, is_plan_cache_auth_failure,
    list_plan_cache, summarize_monitor_records,
};
pub use result::{ExecutionToken, ResultToken};
pub use statement::StatementToken;
pub use transaction::{
    InvalidatedByTransaction, TransactionFailure, TransactionReceipt, TransactionSettingsReceipt,
};
pub use workflow::{
    BatchInsertFailure, BatchInsertReport, ImportError, ImportLimits, ImportTable, SqlBatchFailure,
    SqlBatchReport, execute_batch_insert, execute_sql_batch, parse_delimited_import,
};

use crate::database::error::{DatabaseErrorKind, Result};
use std::{fmt, time::Duration};

/// One absolute operation deadline, shared unchanged across all inner exchanges.
/// Construct it when the operation is ready to start; waiting before use consumes its budget too.
/// ```compile_fail
/// use ts5250_hostserver::client::database::Deadline;
/// fn forge() -> Deadline { Deadline(todo!()) }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::client::database::Deadline;
/// let deadline = Deadline::after(std::time::Duration::from_secs(1)).unwrap();
/// let _ = deadline.absolute();
/// ```
#[derive(Clone, Copy)]
pub struct Deadline(super::config::Deadline);
impl Deadline {
    /// Admit a nonzero duration of at most one day before computing the absolute instant.
    pub fn after(duration: Duration) -> Result<Self> {
        if duration.is_zero() || duration > Duration::from_secs(86400) {
            return Err(DatabaseErrorKind::InvalidInput.into());
        }
        Ok(Self(super::config::Deadline::after(duration)))
    }
    /// Borrow the same absolute budget for each exchange rather than restarting its duration.
    pub(crate) const fn absolute(&self) -> super::config::Deadline {
        self.0
    }
}
impl fmt::Debug for Deadline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Deadline { redacted }")
    }
}

/// An authenticated SQL conversation and its one retention/work/registry domain.
/// Dropping this owner closes locally; remote cleanup requires later explicit resource operations.
pub struct Database {
    framed: super::connection::FramedConnection,
    options: DatabaseOptions,
    manual_transaction_active: bool,
    attributes: crate::database::attributes::AttributeReply,
    cancel_target: Option<std::sync::Arc<cancel::CancelTarget>>,
    open_diagnostics: [crate::database::diagnostic::DiagnosticReply; 2],
    registry: registry::Registry,
    ledger: crate::database::limits::RetainedLedger,
    session: crate::database::limits::WorkBudget,
    metadata: crate::handshake::StartServiceReply,
    peer: std::net::IpAddr,
    authenticated_version: u32,
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "T5-T8 consume the retained Database operation owners"
        )
    )]
    close_timeout: Duration,
    _lease: crate::database::limits::RetentionLease,
}
impl Database {
    /// Consume exactly one authenticated Database connection and negotiate mandatory SQL policy.
    pub async fn open(
        connection: super::Connection,
        mut options: DatabaseOptions,
        deadline: Deadline,
    ) -> std::result::Result<Self, DatabaseFailure> {
        use super::Phase;
        use crate::database::limits::{Resource, RetainedLedger, WorkBudget};
        let requested =
            usize::try_from(options.limits().get(Resource::FrameBytes)).map_err(|_| {
                local_failure(
                    DatabaseErrorKind::Overflow,
                    DatabaseStage::Initialize,
                    super::Delivery::NotSent,
                    0,
                )
            })?;
        let mut parts = connection
            .into_database_parts(requested, Phase::DatabaseOpen)
            .map_err(|error| DatabaseFailure::transport(error, DatabaseStage::Initialize, 0))?;
        let setup = (|| {
            options.lower_frame_cap(parts.effective_frame_cap)?;
            validate_version(parts.authenticated_version, options.extended_formats())?;
            Ok::<_, crate::database::error::DatabaseError>(())
        })();
        if let Err(error) = setup {
            parts.framed.abort();
            return Err(local_failure(
                error.kind(),
                DatabaseStage::Initialize,
                super::Delivery::NotSent,
                0,
            ));
        }
        let ledger = RetainedLedger::new(options.limits());
        let mut session = WorkBudget::new(options.limits().clone());
        let affinity = session.affinity();
        let mut control = session.execution();
        let result = {
            let mut work = control.operation(&mut session).map_err(|error| {
                local_failure(
                    error.kind(),
                    DatabaseStage::Initialize,
                    super::Delivery::NotSent,
                    0,
                )
            })?;
            async {
                deadline
                    .absolute()
                    .check(Phase::DatabaseOpen, super::Delivery::NotSent)
                    .map_err(|error| {
                        DatabaseFailure::transport(error, DatabaseStage::Initialize, 0)
                    })?;
                let inherited = parts.metadata.retained_capacity().ok_or_else(|| {
                    local_failure(
                        DatabaseErrorKind::Overflow,
                        DatabaseStage::Initialize,
                        super::Delivery::NotSent,
                        0,
                    )
                })?;
                let retained = std::mem::size_of::<Self>()
                    .checked_add(WorkBudget::retained_control_bytes())
                    .and_then(|bytes| bytes.checked_add(2 * std::mem::size_of::<usize>()))
                    .and_then(|bytes| bytes.checked_add(inherited))
                    .ok_or_else(|| {
                        local_failure(
                            DatabaseErrorKind::Overflow,
                            DatabaseStage::Initialize,
                            super::Delivery::NotSent,
                            0,
                        )
                    })?;
                // The ledger and session identities already exist; their fixed control costs still consume this open operation.
                work.charge(crate::database::limits::LEDGER_BYTES)
                    .map_err(|error| {
                        local_failure(
                            error.kind(),
                            DatabaseStage::Initialize,
                            super::Delivery::NotSent,
                            0,
                        )
                    })?;
                work.charge(u64::try_from(retained).map_err(|_| {
                    local_failure(
                        DatabaseErrorKind::Overflow,
                        DatabaseStage::Initialize,
                        super::Delivery::NotSent,
                        0,
                    )
                })?)
                .map_err(|error| {
                    local_failure(
                        error.kind(),
                        DatabaseStage::Initialize,
                        super::Delivery::NotSent,
                        0,
                    )
                })?;
                let lease = ledger.lease(retained, 1).map_err(|error| {
                    local_failure(
                        error.kind(),
                        DatabaseStage::Initialize,
                        super::Delivery::NotSent,
                        0,
                    )
                })?;
                let pending =
                    registry::RegistryPending::initialize(ledger.clone(), affinity, &mut work)
                        .map_err(|error| {
                            local_failure(
                                error.kind(),
                                DatabaseStage::Initialize,
                                super::Delivery::NotSent,
                                0,
                            )
                        })?;
                let requests = exchange::open_requests(
                    &options,
                    parts.authenticated_version,
                    &ledger,
                    &mut work,
                )
                .map_err(|error| {
                    local_failure(
                        error.kind(),
                        DatabaseStage::Initialize,
                        super::Delivery::NotSent,
                        0,
                    )
                })?;
                let (attributes, diagnostics) = exchange::open_attributes(
                    &mut parts.framed,
                    requests,
                    &options,
                    deadline.absolute(),
                    &ledger,
                    &mut work,
                )
                .await?;
                let cancel_target = match cancel::CancelTarget::capture(
                    &attributes,
                    parts.peer,
                    parts.context.clone(),
                    &options,
                    &ledger,
                    &mut work,
                ) {
                    Ok(target) => target,
                    Err(error) => {
                        let [_, diagnostics] = diagnostics;
                        return Err(local_failure(
                            error.kind(),
                            DatabaseStage::CancelAuthority,
                            super::Delivery::ReplyReceived,
                            2,
                        )
                        .with_diagnostics(Some(diagnostics)));
                    }
                };
                if let Err(error) = deadline
                    .absolute()
                    .check(Phase::DatabaseAttributes, super::Delivery::ReplyReceived)
                {
                    let [_, diagnostics] = diagnostics;
                    return Err(DatabaseFailure::transport(
                        error,
                        DatabaseStage::CancelAuthority,
                        2,
                    )
                    .with_diagnostics(Some(diagnostics)));
                }
                Ok::<_, DatabaseFailure>((pending, lease, attributes, diagnostics, cancel_target))
            }
            .await
        };
        match result {
            Err(error) => {
                parts.framed.abort();
                Err(error)
            }
            Ok((pending, lease, attributes, diagnostics, cancel_target)) => Ok(Self {
                framed: parts.framed,
                options,
                manual_transaction_active: false,
                attributes,
                cancel_target,
                open_diagnostics: diagnostics,
                registry: pending.install(control),
                ledger,
                session,
                metadata: parts.metadata,
                peer: parts.peer,
                authenticated_version: parts.authenticated_version,
                close_timeout: parts.close_timeout,
                _lease: lease,
            }),
        }
    }
    /// All application operations share the same control-lease and socket admission.
    fn ensure_available(
        &mut self,
        stage: DatabaseStage,
    ) -> std::result::Result<(), DatabaseFailure> {
        use super::Delivery;
        use DatabaseErrorKind as Kind;
        let unavailable = self
            .cancel_target
            .as_ref()
            .and_then(|target| target.unavailable());
        if !self.framed.is_open() || unavailable == Some(Kind::Closed) {
            self.framed.abort();
            return Err(local_failure(Kind::Closed, stage, Delivery::NotSent, 0));
        }
        if let Some(kind) = unavailable {
            return Err(DatabaseFailure::ready_input(
                DatabaseFailureCause::Local(kind),
                stage,
            ));
        }
        Ok(())
    }

    /// Borrow the final validated server declarations, including their complete original envelope.
    pub fn attributes(&self) -> &crate::database::attributes::AttributeReply {
        &self.attributes
    }
    /// Report whether this open conversation has a validated cancellation target.
    pub fn supports_cancellation(&self) -> bool {
        self.framed.is_open() && self.cancel_target.is_some()
    }
    /// Borrow both exchanges' diagnostics, preserving warnings alongside the final server attributes.
    pub fn open_diagnostics(
        &self,
    ) -> impl ExactSizeIterator<Item = &crate::database::diagnostic::DiagnosticReply> {
        self.open_diagnostics.iter()
    }
    /// Borrow the admitted policy, including the effective frame cap and current transaction settings.
    pub fn options(&self) -> &DatabaseOptions {
        &self.options
    }
    /// Inspect the last supported transaction settings acknowledged by this conversation.
    /// Auto-commit is established by the acknowledged request, with isolation also checked
    /// against the final server parser options.
    pub const fn transaction_options(&self) -> TransactionOptions {
        self.options.transaction_options()
    }
    /// Explicitly borrow inherited authentication metadata without implicit identifiers.
    pub fn metadata(&self) -> &crate::handshake::StartServiceReply {
        &self.metadata
    }
    /// Explicitly inspect the selected address without automatic formatting.
    pub const fn peer_ip(&self) -> std::net::IpAddr {
        self.peer
    }
    /// Inspect the version authenticated before SQL negotiation.
    pub const fn authenticated_version(&self) -> u32 {
        self.authenticated_version
    }
}
impl fmt::Debug for Database {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Database { redacted }")
    }
}
/// Source gates mandatory precision63/true-auto and the explicitly selected metadata format.
fn validate_version(
    version: u32,
    formats: crate::database::attributes::ExtendedFormats,
) -> Result<()> {
    if version < 0x0005_0300
        || (formats == crate::database::attributes::ExtendedFormats::SuperExtended
            && version < 0x0005_0400)
    {
        return Err(DatabaseErrorKind::UnsupportedCapability.into());
    }
    Ok(())
}
/// Keep local failure progress separate from host SQL meaning and earlier completed exchanges.
fn local_failure(
    kind: DatabaseErrorKind,
    stage: DatabaseStage,
    delivery: super::Delivery,
    completed: u32,
) -> DatabaseFailure {
    let phase = match stage {
        DatabaseStage::Initialize => super::Phase::DatabaseOpen,
        DatabaseStage::SetAttributes
        | DatabaseStage::RetrieveAttributes
        | DatabaseStage::CancelAuthority
        | DatabaseStage::CancelSetup => super::Phase::DatabaseAttributes,
        _ => super::Phase::DatabaseExchange,
    };
    let completion = if delivery == super::Delivery::NotSent {
        BusinessCompletion::NotStarted
    } else {
        BusinessCompletion::Unknown
    };
    DatabaseFailure::closed(
        DatabaseFailureCause::Local(kind),
        phase,
        stage,
        delivery,
        completion,
        completed,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{ClientErrorKind, Delivery, Phase};

    #[test]
    fn deadline_admission_has_exact_nonzero_one_day_boundaries() {
        for duration in [
            Duration::ZERO,
            Duration::from_secs(86400) + Duration::from_nanos(1),
        ] {
            assert_eq!(
                Deadline::after(duration).unwrap_err().kind(),
                DatabaseErrorKind::InvalidInput
            );
        }
        for duration in [Duration::from_nanos(1), Duration::from_secs(86400)] {
            assert!(Deadline::after(duration).is_ok());
        }
    }

    #[tokio::test]
    async fn repeated_inner_retrieval_keeps_the_original_absolute_expiry() {
        let deadline = Deadline::after(Duration::from_millis(20)).unwrap();
        let first = deadline.absolute();
        tokio::time::sleep(Duration::from_millis(30)).await;
        for inner in [first, deadline.absolute(), deadline.absolute()] {
            let error = inner.check(Phase::Exchange, Delivery::NotSent).unwrap_err();
            assert_eq!(error.kind(), ClientErrorKind::Timeout);
        }
    }
}

#[cfg(test)]
mod open_tests;

#[cfg(test)]
mod statement_tests;

#[cfg(test)]
mod execute_tests;

#[cfg(test)]
mod fetch_tests;

#[cfg(test)]
mod cleanup_tests;
