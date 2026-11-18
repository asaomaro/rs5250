//! The fixed Source delay runs in the target job; the control receipt and target result are separate (F26).
use super::{DEFAULT_CCSID, database_failure, fixed_failure, operation_deadline, support};
use serde_json::{Value, json};
use std::time::Duration;
use ts5250_hostserver::{
    auth::{AdditionalFactor, Credentials},
    client::{
        Client, Delivery,
        database::{
            BusinessCompletion, CancelOutcome, ControlCloseOutcome, Database, Execution,
            ExecutionFailure, ExecutionOutcome,
        },
    },
    database::{
        limits::{DatabaseLimits, RetainedLedger, WorkBudget},
        request::{SqlText, StatementKind, TextMode},
    },
    handshake::Service,
};

pub(super) struct Fixtures {
    baseline: SqlText,
    delayed: SqlText,
}

impl Fixtures {
    pub(super) fn new() -> Result<Self, ()> {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut budget = WorkBudget::new(limits);
        let mut counter = budget.execution();
        let mut work = counter.operation(&mut budget).map_err(|_| ())?;
        let mut encode = |sql| {
            SqlText::new(sql, DEFAULT_CCSID, TextMode::Short, &ledger, &mut work).map_err(|_| ())
        };
        Ok(Self {
            baseline: encode("CALL QSYS2.QCMDEXC('QSYS/DLYJOB DLY(2)')")?,
            delayed: encode("CALL QSYS2.QCMDEXC('QSYS/DLYJOB DLY(15)')")?,
        })
    }
}

pub(super) struct Evidence {
    baseline_completed: bool,
    request_acknowledged: bool,
    request_delivery: Delivery,
    target: &'static str,
    control_closed: bool,
    control_close_failed: bool,
    control_end_job: Delivery,
}

impl Default for Evidence {
    fn default() -> Self {
        Self {
            baseline_completed: false,
            request_acknowledged: false,
            request_delivery: Delivery::NotSent,
            target: "not_started",
            control_closed: false,
            control_close_failed: false,
            control_end_job: Delivery::NotSent,
        }
    }
}

impl Evidence {
    pub(super) fn document(&self) -> Value {
        json!({
            "baseline_completed":self.baseline_completed,
            "request_acknowledged":self.request_acknowledged,
            "request_delivery":support::delivery_name(self.request_delivery),
            "target":self.target,
            "control_closed":self.control_closed,
            "control_close_failed":self.control_close_failed,
            "control_end_job":support::delivery_name(self.control_end_job),
        })
    }

    pub(super) fn maximum() -> Value {
        Self {
            request_delivery: Delivery::ReplyReceived,
            control_end_job: Delivery::ReplyReceived,
            ..Self::default()
        }
        .document()
    }

    fn record_control_close(&mut self, outcome: ControlCloseOutcome) {
        self.control_closed = true;
        self.control_end_job = match outcome {
            ControlCloseOutcome::Closed { end_job } => end_job,
            ControlCloseOutcome::ClosedAfterShutdownFailure { end_job, .. } => {
                self.control_close_failed = true;
                end_job
            }
        };
    }
}

fn mismatch() -> Value {
    fixed_failure("fixture_mismatch", "database_exchange")
}

fn delay_completed(execution: &Execution) -> bool {
    execution.evidence().completion() == BusinessCompletion::Completed
        && matches!(
            execution.outcome(),
            ExecutionOutcome::NoResult | ExecutionOutcome::Update(_)
        )
}

fn observe_target(
    result: Result<Execution, ExecutionFailure>,
    completed: &mut u8,
    evidence: &mut Evidence,
) -> Result<(), Value> {
    match result {
        Ok(execution) if delay_completed(&execution) => {
            evidence.target = "completed";
            *completed += 1;
            Ok(())
        }
        Ok(_) => {
            evidence.target = "unknown";
            Err(mismatch())
        }
        Err(error) => {
            let failure = error.failure();
            evidence.target = match failure.completion() {
                BusinessCompletion::NotStarted => "not_started",
                BusinessCompletion::Rejected => "rejected",
                BusinessCompletion::Unknown => "unknown",
                BusinessCompletion::Completed => {
                    *completed += 1;
                    "completed"
                }
            };
            Err(database_failure(failure))
        }
    }
}

pub(super) async fn run(
    db: &mut Database,
    client: &Client,
    authentication: (Credentials, Option<AdditionalFactor>),
    fixtures: Fixtures,
    timeout: Duration,
    completed: &mut u8,
    evidence: &mut Evidence,
) -> Result<(), Value> {
    if !db.supports_cancellation() {
        return Err(fixed_failure("unsupported_capability", "database_exchange"));
    }

    let baseline = db
        .prepare(
            fixtures.baseline,
            StatementKind::Call,
            operation_deadline(timeout)?,
        )
        .await
        .map_err(|error| database_failure(&error))?;
    let pending = db
        .start_execute(&baseline, &[])
        .map_err(|error| database_failure(&error))?;
    let result = pending
        .run(operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;
    if !delay_completed(&result) {
        return Err(mismatch());
    }
    evidence.baseline_completed = true;
    *completed += 1;
    db.close_statement(&baseline, operation_deadline(timeout)?)
        .await
        .map_err(|error| database_failure(error.failure()))?;

    let statement = db
        .prepare(
            fixtures.delayed,
            StatementKind::Call,
            operation_deadline(timeout)?,
        )
        .await
        .map_err(|error| database_failure(&error))?;
    let control = client
        .connect(Service::Database, authentication.0, authentication.1)
        .await
        .map_err(support::failure)?;
    let target_deadline = operation_deadline(timeout)?;
    let mut pending = db
        .start_execute(&statement, &[])
        .map_err(|error| database_failure(&error))?;
    let ticket = pending
        .cancel_ticket()
        .map_err(|error| fixed_failure(error.kind().code(), "database_exchange"))?;
    let run = pending.run(target_deadline);
    tokio::pin!(run);
    tokio::select! {
        biased;
        result = &mut run => {
            drop(control);
            evidence.control_closed = true;
            observe_target(result, completed, evidence)?;
            return Err(fixed_failure("cancel_not_active", "database_exchange"));
        }
        () = tokio::time::sleep(Duration::from_millis(250)) => {}
    }
    let (target, outcome) =
        tokio::join!(run, ticket.request(control, operation_deadline(timeout)?),);
    let target = observe_target(target, completed, evidence);
    match outcome {
        Ok(receipt) => {
            evidence.request_acknowledged = receipt.outcome() == CancelOutcome::CancelRequested;
            evidence.request_delivery = Delivery::ReplyReceived;
            let close = receipt.control_close();
            evidence.record_control_close(close);
            if let ControlCloseOutcome::ClosedAfterShutdownFailure { kind, .. } = close {
                return Err(fixed_failure(support::error_kind(kind), "close"));
            }
            target
        }
        Err(error) => {
            evidence.request_delivery = error.cancel_delivery();
            evidence.record_control_close(error.control_close());
            Err(database_failure(error.failure()))
        }
    }
}
