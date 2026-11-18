//! The control connection owns its setup, checked cancel write, diagnostic reply and local close.
//! The caller's original SQL result is observed independently (AS400JDBCConnectionImpl.cancel, F26).
use super::{CancelTarget, ControlConnection};
use crate::{
    client::{
        ClientErrorKind, Connection, Delivery, Phase,
        database::{
            CancelTicket, DatabaseFailure, DatabaseStage, Deadline, exchange, execute,
            gate::CancelLease, local_failure,
        },
    },
    database::{
        diagnostic::DiagnosticReply,
        error::{DatabaseErrorKind as Kind, Result as Admission},
        limits::{DatabaseLimits, OperationWork, Resource, RetentionLease, WorkBudget},
        request::StatementRequest,
        wire::OwnedRequest,
    },
};
use std::{fmt, mem::size_of};

/// Receipt for requesting cancellation of an authenticated host job.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CancelOutcome {
    CancelRequested,
}

/// Local disposition of the dedicated control connection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlCloseOutcome {
    Closed {
        end_job: Delivery,
    },
    ClosedAfterShutdownFailure {
        kind: ClientErrorKind,
        end_job: Delivery,
    },
}

/// Independently observed control replies and local close after the cancel request was acknowledged.
pub struct CancelReceipt {
    setup: DiagnosticReply,
    cancellation: DiagnosticReply,
    control_close: ControlCloseOutcome,
    _lease: RetentionLease,
}

impl CancelReceipt {
    /// A matching acknowledged request to cancel the job.
    pub const fn outcome(&self) -> CancelOutcome {
        CancelOutcome::CancelRequested
    }

    pub fn setup_diagnostics(&self) -> &DiagnosticReply {
        &self.setup
    }

    pub fn diagnostics(&self) -> &DiagnosticReply {
        &self.cancellation
    }

    pub const fn control_close(&self) -> ControlCloseOutcome {
        self.control_close
    }
}

/// Progress for an unsuccessful attempt to request cancellation using a consumed control owner.
pub struct CancelFailure {
    failure: DatabaseFailure,
    setup: Option<DiagnosticReply>,
    control_close: ControlCloseOutcome,
    _lease: Option<RetentionLease>,
}

impl CancelFailure {
    pub fn failure(&self) -> &DatabaseFailure {
        &self.failure
    }

    /// Delivery of the cancel request itself. Setup has its own stage and delivery.
    pub fn cancel_delivery(&self) -> Delivery {
        if self.failure.stage() == DatabaseStage::CancelRequest {
            self.failure.delivery()
        } else {
            Delivery::NotSent
        }
    }

    pub fn setup_diagnostics(&self) -> Option<&DiagnosticReply> {
        self.setup.as_ref()
    }

    pub const fn control_close(&self) -> ControlCloseOutcome {
        self.control_close
    }
}

impl fmt::Debug for CancelReceipt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CancelReceipt { redacted }")
    }
}

impl fmt::Debug for CancelFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CancelFailure { redacted }")
    }
}

impl fmt::Display for CancelFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.failure, f)
    }
}

impl std::error::Error for CancelFailure {}

impl CancelTicket {
    /// Consume a separate, authenticated Database connection to request cancellation once.
    /// Observe the original SQL outcome through the original operation's future.
    #[allow(
        clippy::result_large_err,
        reason = "preserve charged diagnostics on control failure"
    )]
    pub async fn request(
        self,
        control: Connection,
        deadline: Deadline,
    ) -> Result<CancelReceipt, CancelFailure> {
        let before_setup = |failure| CancelFailure {
            failure,
            setup: None,
            control_close: ControlCloseOutcome::Closed {
                end_job: Delivery::NotSent,
            },
            _lease: None,
        };
        let lease = self.acquire().map_err(|error| {
            before_setup(local_failure(
                error.kind(),
                DatabaseStage::CancelAuthority,
                Delivery::NotSent,
                0,
            ))
        })?;
        let target = lease.target();
        let cap = usize::try_from(target.control_options.limits().get(Resource::FrameBytes))
            .map_err(|_| {
                before_setup(local_failure(
                    Kind::Overflow,
                    DatabaseStage::CancelControl,
                    Delivery::NotSent,
                    0,
                ))
            })?;
        let mut parts = target
            .authorize_control(control, cap)
            .map_err(before_setup)?;
        let mut setup = None;
        let mut owner = None;
        let result = run(&mut parts, &lease, deadline, &mut setup, &mut owner).await;
        let control_close = if parts.framed.is_open() {
            let service = result
                .is_ok()
                .then_some(crate::handshake::CloseService::Database);
            let close_deadline = deadline.absolute().stage(parts.close_timeout);
            match parts.framed.close(service, close_deadline).await {
                Ok(()) => ControlCloseOutcome::Closed {
                    end_job: if service.is_some() {
                        Delivery::PossiblySent
                    } else {
                        Delivery::NotSent
                    },
                },
                Err(error) => ControlCloseOutcome::ClosedAfterShutdownFailure {
                    kind: error.kind(),
                    end_job: error.delivery(),
                },
            }
        } else {
            ControlCloseOutcome::Closed {
                end_job: Delivery::NotSent,
            }
        };
        parts.framed.abort();
        match result {
            Ok(cancellation) => Ok(CancelReceipt {
                setup: setup.expect("cancel was preceded by confirmed control setup"),
                cancellation,
                control_close,
                _lease: owner.expect("admitted cancel receipt"),
            }),
            Err(failure) => Err(CancelFailure {
                failure,
                setup,
                control_close,
                _lease: owner,
            }),
        }
    }
}

fn preflight(
    target: &CancelTarget,
    parts_version: u32,
    work: &mut OperationWork<'_>,
) -> Admission<([OwnedRequest; 2], RetentionLease)> {
    let (limits, ledger) = (work.limits(), &target.ledger);
    limits.check(Resource::OperationFrames, 5)?;
    // The standard Database EndJob is a fixed forty bytes and has no reply.
    work.frame(40)?;
    let size = size_of::<CancelReceipt>().max(size_of::<CancelFailure>());
    work.charge(u64::try_from(size).map_err(|_| Kind::Overflow)?)?;
    let owner = ledger.lease(size, 1)?;
    let set = exchange::open_set_request(&target.control_options, parts_version, ledger, work)?;
    let job = target.job(work)?;
    let cancel = exchange::physical_request(
        StatementRequest::cancel(0, &job).encode_owned(ledger, work)?,
        target.control_options.compression(),
        work,
    )?;
    Ok(([set, cancel], owner))
}

async fn run(
    parts: &mut ControlConnection,
    lease: &CancelLease,
    deadline: Deadline,
    setup: &mut Option<DiagnosticReply>,
    owner: &mut Option<RetentionLease>,
) -> Result<DiagnosticReply, DatabaseFailure> {
    let target = lease.target();
    let absolute = deadline.absolute();
    let stage = DatabaseStage::CancelSetup;
    let setup_error = |error: crate::database::error::DatabaseError| {
        local_failure(error.kind(), stage, Delivery::NotSent, 0)
    };
    absolute
        .check(Phase::DatabaseAttributes, Delivery::NotSent)
        .map_err(|error| DatabaseFailure::transport(error, stage, 0))?;
    let mut settings = target.control_options.limits().settings();
    settings.set(
        Resource::FrameBytes,
        u64::try_from(parts.effective_frame_cap).map_err(|_| setup_error(Kind::Overflow.into()))?,
    );
    let limits = DatabaseLimits::new(settings).map_err(setup_error)?;
    let work_size = WorkBudget::retained_control_bytes();
    let _work_lease = target.ledger.lease(work_size, 1).map_err(setup_error)?;
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let mut work = execution.operation(&mut session).map_err(setup_error)?;
    work.charge(u64::try_from(work_size).map_err(|_| setup_error(Kind::Overflow.into()))?)
        .map_err(setup_error)?;
    let ([set, cancel], admitted_owner) =
        preflight(target, parts.authenticated_version, &mut work).map_err(setup_error)?;
    *owner = Some(admitted_owner);

    let options = &target.control_options;
    let ledger = &target.ledger;
    let compression = options.compression();
    let (attributes, diagnostics) = exchange::attribute_exchange(
        &mut parts.framed,
        set,
        exchange::AttributeExchangePolicy {
            deadline: absolute,
            compression,
            formats: options.extended_formats(),
            isolation: options.isolation(),
            stage,
            completed: 0,
            current_server_ccsid: None,
        },
        ledger,
        &mut work,
    )
    .await?;
    let server_ccsid = attributes
        .record(0)
        .expect("fresh control attributes require a record")
        .server_ccsid();
    *setup = Some(diagnostics);

    let phase = Phase::DatabaseExchange;
    let stage = DatabaseStage::CancelRequest;
    let exchange = parts
        .framed
        .begin_database_with_write_admission(cancel, &mut work, absolute, phase, || {
            lease.start_write()
        })
        .await
        .map_err(|error| exchange::failure(error, stage, Delivery::NotSent, 1))?;
    let reply = exchange::execution_reply(
        exchange,
        exchange::StatementReplyPolicy {
            deadline: absolute,
            compression,
            server_ccsid,
            stage,
            completed: 1,
            prepare: false,
        },
        true,
        ledger,
        &mut work,
    )
    .await?;
    if let Err(cause) = execute::validate_semantics(&reply.diagnostics, false, &mut work) {
        return Err(
            execute::business_failure(cause, stage, 1).with_diagnostics(Some(reply.diagnostics))
        );
    }
    match absolute
        .check(phase, Delivery::ReplyReceived)
        .and_then(|()| reply.exchange.finish())
    {
        Ok(()) => Ok(reply.diagnostics),
        Err(error) => {
            Err(DatabaseFailure::transport(error, stage, 1)
                .with_diagnostics(Some(reply.diagnostics)))
        }
    }
}
