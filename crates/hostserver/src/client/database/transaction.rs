//! A transaction boundary uses the cleanup owner's deadline, actual operation budget and socket.
//! JDTransactionManager.commit and rollback define the request shape (parent research F11/F48).
use super::{
    BusinessCompletion, CleanupReport, Database, DatabaseFailure, DatabaseFailureCause,
    DatabaseStage, Deadline, TransactionOptions,
    cleanup::CleanupOwner,
    exchange::{self, AttributeExchangePolicy, StatementReplyPolicy},
    execute, local_failure,
    registry::CleanupSelection,
};
use crate::{
    client::{Delivery, Phase, config::Deadline as AbsoluteDeadline},
    database::{
        attributes::{Attribute, AttributeReply},
        diagnostic::DiagnosticReply,
        error::{DatabaseErrorKind as Kind, Result as Admission},
        limits::RetentionLease,
        request::{StatementRequest, Transaction},
        wire::OwnedRequest,
    },
};
use std::{error::Error, fmt, mem::size_of};

/// Local owners retired by the confirmed pre-boundary cleanup.
pub struct InvalidatedByTransaction(CleanupReport);

impl InvalidatedByTransaction {
    /// Borrow the ordered cleanup receipts and the released resource counts.
    pub fn cleanup(&self) -> &CleanupReport {
        &self.0
    }
}

/// Acknowledgment of one explicit hold-free boundary, together with its local invalidations.
pub struct TransactionReceipt {
    operation: Transaction,
    invalidated: InvalidatedByTransaction,
    diagnostics: DiagnosticReply,
    _lease: RetentionLease,
}

impl TransactionReceipt {
    /// Inspect which boundary the host acknowledged.
    pub const fn operation(&self) -> Transaction {
        self.operation
    }

    /// Inspect the pre-boundary invalidations. Released statements require preparation again.
    pub fn invalidated(&self) -> &InvalidatedByTransaction {
        &self.invalidated
    }

    /// Explicitly borrow the acknowledgment and any parsed diagnostics.
    pub fn diagnostics(&self) -> &DiagnosticReply {
        &self.diagnostics
    }
}

impl fmt::Debug for TransactionReceipt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TransactionReceipt { redacted }")
    }
}

/// The failing exchange and any admitted cleanup evidence from before the boundary.
pub struct TransactionFailure {
    failure: DatabaseFailure,
    cleanup: Option<CleanupReport>,
    commit: Option<DiagnosticReply>,
    settings: Option<DiagnosticReply>,
    _lease: Option<RetentionLease>,
}

impl TransactionFailure {
    /// Inspect the latest exchange's delivery, completion, and diagnostics.
    pub fn failure(&self) -> &DatabaseFailure {
        &self.failure
    }

    /// Inspect full or partial pre-boundary cleanup, when it was admitted.
    pub fn cleanup(&self) -> Option<&CleanupReport> {
        self.cleanup.as_ref()
    }
    /// An active manual transaction may already have been committed before a setter failed.
    pub fn commit_diagnostics(&self) -> Option<&DiagnosticReply> {
        self.commit.as_ref()
    }
    /// A set request may have been acknowledged before confirmation of its resulting attributes failed.
    pub fn settings_diagnostics(&self) -> Option<&DiagnosticReply> {
        self.settings.as_ref()
    }
    fn after_cleanup(
        failure: DatabaseFailure,
        cleanup: Option<CleanupReport>,
        lease: RetentionLease,
    ) -> Self {
        Self {
            failure,
            cleanup,
            commit: None,
            settings: None,
            _lease: Some(lease),
        }
    }
}

impl From<DatabaseFailure> for TransactionFailure {
    fn from(failure: DatabaseFailure) -> Self {
        Self {
            failure,
            cleanup: None,
            commit: None,
            settings: None,
            _lease: None,
        }
    }
}

impl fmt::Debug for TransactionFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.failure, f)
    }
}

impl fmt::Display for TransactionFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.failure, f)
    }
}

impl Error for TransactionFailure {}

/// Newly confirmed transaction settings and the ordered evidence used to install them.
pub struct TransactionSettingsReceipt {
    options: TransactionOptions,
    invalidated: InvalidatedByTransaction,
    commit: Option<DiagnosticReply>,
    attributes: [DiagnosticReply; 2],
    _lease: RetentionLease,
}

impl TransactionSettingsReceipt {
    /// Inspect the settings installed after successful final attribute validation.
    pub const fn options(&self) -> TransactionOptions {
        self.options
    }

    /// Inspect local invalidations performed before the settings change.
    pub fn invalidated(&self) -> &InvalidatedByTransaction {
        &self.invalidated
    }

    /// Borrow the preceding commit acknowledgment when enabling auto-commit during active manual work.
    pub fn commit_diagnostics(&self) -> Option<&DiagnosticReply> {
        self.commit.as_ref()
    }

    /// Borrow the set and retrieve acknowledgments in wire order.
    pub fn attribute_diagnostics(&self) -> &[DiagnosticReply; 2] {
        &self.attributes
    }
}

impl fmt::Debug for TransactionSettingsReceipt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TransactionSettingsReceipt { redacted }")
    }
}

#[allow(
    clippy::result_large_err,
    reason = "retain acquired reply and cleanup evidence without allocating on failure"
)]
impl Database {
    /// Release tracked SQL resources and request commit with hold disabled.
    pub async fn commit(
        &mut self,
        deadline: Deadline,
    ) -> Result<TransactionReceipt, TransactionFailure> {
        self.transaction_boundary(Transaction::Commit, deadline)
            .await
    }

    /// Release tracked SQL resources and request rollback with hold disabled.
    pub async fn rollback(
        &mut self,
        deadline: Deadline,
    ) -> Result<TransactionReceipt, TransactionFailure> {
        self.transaction_boundary(Transaction::Rollback, deadline)
            .await
    }

    /// Change the current transaction settings after releasing tracked SQL resources.
    /// Enabling auto-commit commits acknowledged manual work before setting attributes.
    pub async fn set_transaction(
        &mut self,
        settings: TransactionOptions,
        deadline: Deadline,
    ) -> Result<TransactionSettingsReceipt, TransactionFailure> {
        let stage = DatabaseStage::SetAttributes;
        let phase = Phase::DatabaseAttributes;
        if !self.framed.is_open() {
            return Err(local_failure(Kind::Closed, stage, Delivery::NotSent, 0).into());
        }
        let absolute = deadline.absolute();
        let check_deadline = || {
            absolute.check(phase, Delivery::NotSent).map_err(|error| {
                DatabaseFailure::ready_input(DatabaseFailureCause::Transport(error.kind()), stage)
            })
        };
        check_deadline()?;
        let needs_commit =
            self.manual_transaction_active && !self.options.auto_commit() && settings.auto_commit();
        let formats = self.options.extended_formats();
        let mut owner =
            self.admit_cleanup(CleanupSelection::All, if needs_commit { 6 } else { 4 })?;
        let (commit, [set, retrieve], lease) =
            match prepare_settings(&mut owner, settings, needs_commit) {
                Ok(prepared) => prepared,
                Err(error) if matches!(error.kind(), Kind::Internal | Kind::Closed) => {
                    owner.framed.abort();
                    return Err(local_failure(error.kind(), stage, Delivery::NotSent, 0).into());
                }
                Err(error) => return Err(DatabaseFailure::cursor_input(error.kind(), stage).into()),
            };
        check_deadline()?;
        let mut completed = match owner.run(absolute).await {
            Ok(completed) => completed,
            Err(failure) => {
                let (failure, cleanup) = failure.into_parts();
                return Err(TransactionFailure::after_cleanup(failure, cleanup, lease));
            }
        };
        let cleanup = owner.take_report();
        let commit = if let Some(request) = commit {
            match send_boundary(
                &mut owner,
                request,
                DatabaseStage::Commit,
                completed,
                absolute,
            )
            .await
            {
                Ok(diagnostics) => {
                    completed += 1;
                    Some(diagnostics)
                }
                Err(failure) => {
                    return Err(TransactionFailure::after_cleanup(
                        failure,
                        Some(cleanup),
                        lease,
                    ));
                }
            }
        } else {
            None
        };
        let policy = AttributeExchangePolicy {
            deadline: absolute,
            compression: owner.compression,
            formats,
            isolation: settings.isolation(),
            stage,
            completed,
            current_server_ccsid: Some(owner.server_ccsid),
        };
        let (set_attributes, acknowledged_settings) = match send_attributes(&mut owner, set, policy)
            .await
        {
            Ok(receipt) => receipt,
            Err(failure) => {
                let mut failure = TransactionFailure::after_cleanup(failure, Some(cleanup), lease);
                failure.commit = commit;
                return Err(failure);
            }
        };
        drop(set_attributes);
        let final_policy = AttributeExchangePolicy {
            stage: DatabaseStage::RetrieveAttributes,
            completed: completed + 1,
            ..policy
        };
        let (attributes, confirmed_settings) =
            match send_attributes(&mut owner, retrieve, final_policy).await {
                Ok(receipt) => receipt,
                Err(failure) => {
                    let mut failure =
                        TransactionFailure::after_cleanup(failure, Some(cleanup), lease);
                    failure.commit = commit;
                    failure.settings = Some(acknowledged_settings);
                    return Err(failure);
                }
            };
        drop(owner);
        if settings.auto_commit() {
            self.manual_transaction_active = false;
        }
        self.options.set_transaction_options(settings);
        self.attributes = attributes;
        Ok(TransactionSettingsReceipt {
            options: settings,
            invalidated: InvalidatedByTransaction(cleanup),
            commit,
            attributes: [acknowledged_settings, confirmed_settings],
            _lease: lease,
        })
    }

    async fn transaction_boundary(
        &mut self,
        transaction: Transaction,
        deadline: Deadline,
    ) -> Result<TransactionReceipt, TransactionFailure> {
        let stage = match transaction {
            Transaction::Commit => DatabaseStage::Commit,
            Transaction::Rollback => DatabaseStage::Rollback,
        };
        let phase = Phase::DatabaseExchange;
        if !self.framed.is_open() {
            return Err(local_failure(Kind::Closed, stage, Delivery::NotSent, 0).into());
        }
        let absolute = deadline.absolute();
        let check_deadline = || {
            absolute.check(phase, Delivery::NotSent).map_err(|error| {
                DatabaseFailure::ready_input(DatabaseFailureCause::Transport(error.kind()), stage)
            })
        };
        check_deadline()?;
        // There is no verified prepared-statement reuse across this new boundary.
        // Retire the full set in the existing child-first order before asking the host.
        let mut owner = self.admit_cleanup(CleanupSelection::All, 2)?;
        let (request, lease) = match prepare_boundary(&mut owner, transaction) {
            Ok(prepared) => prepared,
            Err(error) if matches!(error.kind(), Kind::Internal | Kind::Closed) => {
                owner.framed.abort();
                return Err(local_failure(error.kind(), stage, Delivery::NotSent, 0).into());
            }
            Err(error) => return Err(DatabaseFailure::cursor_input(error.kind(), stage).into()),
        };
        check_deadline()?;
        let completed = match owner.run(absolute).await {
            Ok(completed) => completed,
            Err(failure) => {
                let (failure, cleanup) = failure.into_parts();
                return Err(TransactionFailure::after_cleanup(failure, cleanup, lease));
            }
        };
        let cleanup = owner.take_report();
        let result = send_boundary(&mut owner, request, stage, completed, absolute).await;
        drop(owner);
        let diagnostics = match result {
            Ok(diagnostics) => diagnostics,
            Err(failure) => {
                return Err(TransactionFailure::after_cleanup(
                    failure,
                    Some(cleanup),
                    lease,
                ));
            }
        };
        self.manual_transaction_active = false;
        Ok(TransactionReceipt {
            operation: transaction,
            invalidated: InvalidatedByTransaction(cleanup),
            diagnostics,
            _lease: lease,
        })
    }
}

fn prepare_settings(
    owner: &mut CleanupOwner<'_>,
    settings: TransactionOptions,
    needs_commit: bool,
) -> Admission<(Option<OwnedRequest>, [OwnedRequest; 2], RetentionLease)> {
    let mut operation = owner.guard.operation(owner.session)?;
    let work = operation.work();
    let commit = if needs_commit {
        let request = StatementRequest::transaction(0, Transaction::Commit)
            .encode_owned(owner.ledger, work)?;
        Some(exchange::physical_request(
            request,
            owner.compression,
            work,
        )?)
    } else {
        None
    };
    let attributes = exchange::attribute_requests(
        &[
            Attribute::AutoCommit(settings.auto_commit()),
            Attribute::CommitmentControl(settings.isolation()),
        ],
        owner.compression,
        owner.ledger,
        work,
    )?;
    let size = size_of::<TransactionSettingsReceipt>().max(size_of::<TransactionFailure>());
    work.charge(u64::try_from(size).map_err(|_| Kind::Overflow)?)?;
    Ok((commit, attributes, owner.ledger.lease(size, 1)?))
}

async fn send_attributes(
    owner: &mut CleanupOwner<'_>,
    request: OwnedRequest,
    policy: AttributeExchangePolicy,
) -> Result<(AttributeReply, DiagnosticReply), DatabaseFailure> {
    let mut operation = match owner.guard.operation(owner.session) {
        Ok(operation) => operation,
        Err(error) => {
            owner.framed.abort();
            return Err(local_failure(
                error.kind(),
                policy.stage,
                Delivery::NotSent,
                policy.completed,
            ));
        }
    };
    exchange::attribute_exchange(
        owner.framed,
        request,
        policy,
        owner.ledger,
        operation.work(),
    )
    .await
}

fn prepare_boundary(
    owner: &mut CleanupOwner<'_>,
    transaction: Transaction,
) -> Admission<(OwnedRequest, RetentionLease)> {
    let mut operation = owner.guard.operation(owner.session)?;
    let work = operation.work();
    let wire = StatementRequest::transaction(0, transaction).encode_owned(owner.ledger, work)?;
    let request = exchange::physical_request(wire, owner.compression, work)?;
    let size = size_of::<TransactionReceipt>().max(size_of::<TransactionFailure>());
    work.charge(u64::try_from(size).map_err(|_| Kind::Overflow)?)?;
    Ok((request, owner.ledger.lease(size, 1)?))
}

async fn send_boundary(
    owner: &mut CleanupOwner<'_>,
    request: OwnedRequest,
    stage: DatabaseStage,
    completed: u32,
    deadline: AbsoluteDeadline,
) -> Result<DiagnosticReply, DatabaseFailure> {
    let phase = Phase::DatabaseExchange;
    let mut operation = match owner.guard.operation(owner.session) {
        Ok(operation) => operation,
        Err(error) => {
            owner.framed.abort();
            return Err(local_failure(
                error.kind(),
                stage,
                Delivery::NotSent,
                completed,
            ));
        }
    };
    let work = operation.work();
    let exchange = owner
        .framed
        .begin_database(request, work, deadline, phase)
        .await
        .map_err(|error| exchange::failure(error, stage, Delivery::NotSent, completed))?;
    let policy = StatementReplyPolicy {
        deadline,
        compression: owner.compression,
        server_ccsid: owner.server_ccsid,
        stage,
        completed,
        prepare: false,
    };
    let reply = exchange::execution_reply(exchange, policy, true, owner.ledger, work).await?;
    if let Err(cause) = execute::validate_semantics(&reply.diagnostics, false, work) {
        return Err(execute::business_failure(cause, stage, completed)
            .with_diagnostics(Some(reply.diagnostics)));
    }
    if let Err(error) = deadline
        .check(phase, Delivery::ReplyReceived)
        .and_then(|()| reply.exchange.finish())
    {
        return Err(DatabaseFailure::closed(
            DatabaseFailureCause::Transport(error.kind()),
            phase,
            stage,
            Delivery::ReplyReceived,
            BusinessCompletion::Unknown,
            completed,
            Some(reply.diagnostics),
        ));
    }
    Ok(reply.diagnostics)
}
