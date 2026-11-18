//! A transaction boundary uses the cleanup owner's deadline, actual operation budget and socket.
//! JDTransactionManager.commit and rollback define the request shape (parent research F11/F48).
use super::{
    BusinessCompletion, CleanupReport, Database, DatabaseFailure, DatabaseFailureCause,
    DatabaseStage, Deadline,
    cleanup::CleanupOwner,
    exchange::{self, StatementReplyPolicy},
    execute, local_failure,
    registry::CleanupSelection,
};
use crate::{
    client::{Delivery, Phase, config::Deadline as AbsoluteDeadline},
    database::{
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
}

impl From<DatabaseFailure> for TransactionFailure {
    fn from(failure: DatabaseFailure) -> Self {
        Self {
            failure,
            cleanup: None,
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
                return Err(TransactionFailure {
                    failure,
                    cleanup,
                    _lease: Some(lease),
                });
            }
        };
        let cleanup = owner.take_report();
        match send_boundary(&mut owner, request, stage, completed, absolute).await {
            Ok(diagnostics) => Ok(TransactionReceipt {
                operation: transaction,
                invalidated: InvalidatedByTransaction(cleanup),
                diagnostics,
                _lease: lease,
            }),
            Err(failure) => Err(TransactionFailure {
                failure,
                cleanup: Some(cleanup),
                _lease: Some(lease),
            }),
        }
    }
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
