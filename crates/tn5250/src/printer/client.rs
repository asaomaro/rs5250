//! The application task owns one printer connection, one report slot, and one output judgment.
use super::{
    connection::{PrinterConnectionError, PrinterConversation, PrinterNotice, PrinterOptions},
    core::{PrinterJobEnd, PrinterStartup},
    job::DecodedPrinterJob,
};
use crate::session::{
    client::SessionTiming,
    replay::{ReplayReader, ReplayScript},
    trace::TraceCapture,
    transport::{TransportConfig, TransportDelivery},
};
use std::{fmt, num::NonZeroUsize, sync::Arc, time::Duration};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
    time::{self, Instant},
};

/// Capture publishes after its reply flushes. Confirm holds the EOJ reply for an explicit judgment.
#[derive(Debug, Clone, Copy)]
pub enum PrinterOutputPolicy {
    Capture,
    Confirm {
        timeout: Duration,
        max_held_events: NonZeroUsize,
        max_held_bytes: NonZeroUsize,
    },
}

/// A job number is local to the printer session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrinterJobId(u64);

impl PrinterJobId {
    /// Return the connection-local serial number for a presentation adapter.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// An output judgment can be applied once, on its original connection.
#[derive(Clone)]
pub struct PrinterOutputToken {
    owner: Arc<()>,
    job: PrinterJobId,
}
impl fmt::Debug for PrinterOutputToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PrinterOutputToken { .. }")
    }
}
impl PrinterOutputToken {
    fn matches(&self, owner: &Arc<()>, job: PrinterJobId) -> bool {
        Arc::ptr_eq(&self.owner, owner) && self.job == job
    }
}

#[derive(Debug)]
pub enum PrinterJobReply {
    Flushed,
    Awaiting(PrinterOutputToken),
}

/// The caller owns a report after taking it from the bounded publication slot.
#[derive(Debug)]
pub struct PrinterJob {
    pub id: PrinterJobId,
    pub decoded: DecodedPrinterJob,
    pub reply: PrinterJobReply,
}

#[derive(Debug)]
pub enum PrinterSessionError {
    Connection(PrinterConnectionError),
    InvalidConfirmationTimeout,
    ConfirmationTimeout,
    ReportQueueFull,
    ReportReceiverClosed,
    JobIdExhausted,
}
impl fmt::Display for PrinterSessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TN5250 printer session: {self:?}")
    }
}
impl std::error::Error for PrinterSessionError {}
impl From<PrinterConnectionError> for PrinterSessionError {
    fn from(value: PrinterConnectionError) -> Self {
        Self::Connection(value)
    }
}

#[derive(Debug, Clone)]
pub enum PrinterEnd {
    Requested,
    Failure(Arc<PrinterSessionError>),
    WorkerStopped,
}

#[derive(Debug, Clone)]
pub enum PrinterState {
    Starting,
    AwaitingDeviceRequest,
    Ready(Arc<PrinterStartup>),
    WaitingForOutput(PrinterJobId),
    ResolvingOutput(PrinterJobId),
    Closed(PrinterEnd),
}

/// Copy the latest state without exposing a watch reference across an await.
#[derive(Clone)]
pub struct PrinterUpdates(watch::Receiver<PrinterState>);
impl PrinterUpdates {
    /// Return the most recent state without keeping the publication locked.
    pub fn latest(&self) -> PrinterState {
        self.0.borrow().clone()
    }

    /// Wait for the latest unseen state. Intermediate states are not buffered.
    pub async fn changed(&mut self) -> Option<PrinterState> {
        self.0.changed().await.ok()?;
        Some(self.0.borrow_and_update().clone())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrinterDecision {
    Written,
    Cancel,
}

/// This status describes the local wire write, independently of the application judgment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrinterReplyDelivery {
    NotSent,
    PossiblySent,
    Flushed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrinterDecisionOutcome {
    NotAccepted,
    Accepted {
        decision: PrinterDecision,
        delivery: PrinterReplyDelivery,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrinterSubmitError {
    Closed,
    StaleToken,
    Busy,
}

pub struct PendingPrinterDecision(oneshot::Receiver<PrinterDecisionOutcome>);
impl PendingPrinterDecision {
    /// Dropping this observation does not retract a decision already admitted by the owner.
    pub async fn wait(self) -> PrinterDecisionOutcome {
        self.0.await.unwrap_or(PrinterDecisionOutcome::NotAccepted)
    }
}

pub struct PrinterSession {
    owner: Arc<()>,
    state: watch::Receiver<PrinterState>,
    startup: watch::Receiver<Option<Arc<PrinterStartup>>>,
    jobs: mpsc::Receiver<PrinterJob>,
    decisions: mpsc::Sender<DecisionCommand>,
    stop: Option<oneshot::Sender<()>>,
    worker: Option<JoinHandle<()>>,
}

type DecisionPermit = Box<dyn Send>;
type AdmitDecision = Box<dyn FnOnce() -> Option<DecisionPermit> + Send>;

struct DecisionCommand {
    token: PrinterOutputToken,
    decision: PrinterDecision,
    admit: AdmitDecision,
    response: oneshot::Sender<PrinterDecisionOutcome>,
}

impl PrinterSession {
    /// Open a printer connection. Startup and job delivery proceed in the single owned task.
    pub async fn connect(
        transport: &TransportConfig,
        options: PrinterOptions,
        timing: SessionTiming,
        policy: PrinterOutputPolicy,
    ) -> Result<Self, PrinterSessionError> {
        Self::validate_policy(policy)?;
        let conversation = PrinterConversation::connect(transport, options, timing).await?;
        Ok(Self::start(conversation, policy))
    }

    /// Open a normal printer session and record fixed diagnostics for this connection.
    pub async fn connect_traced(
        transport: &TransportConfig,
        options: PrinterOptions,
        timing: SessionTiming,
        policy: PrinterOutputPolicy,
        capture: TraceCapture,
    ) -> Result<Self, PrinterSessionError> {
        Self::validate_policy(policy)?;
        let conversation =
            PrinterConversation::connect_traced(transport, options, timing, capture).await?;
        Ok(Self::start(conversation, policy))
    }

    /// Run the normal printer worker against a bounded synthetic peer.
    pub async fn open_replay(
        options: PrinterOptions,
        timing: SessionTiming,
        policy: PrinterOutputPolicy,
        script: ReplayScript,
        capture: Option<TraceCapture>,
    ) -> Result<(Self, ReplayReader), PrinterSessionError> {
        Self::validate_policy(policy)?;
        let (conversation, reader) =
            PrinterConversation::open_replay(options, timing, script, capture).await?;
        Ok((
            Self::start_worker(conversation, policy, Some(reader.clone())),
            reader,
        ))
    }

    fn validate_policy(policy: PrinterOutputPolicy) -> Result<(), PrinterSessionError> {
        if let PrinterOutputPolicy::Confirm { timeout, .. } = policy
            && (timeout.is_zero() || timeout > Duration::from_secs(86_400))
        {
            return Err(PrinterSessionError::InvalidConfirmationTimeout);
        }
        Ok(())
    }

    fn start(conversation: PrinterConversation, policy: PrinterOutputPolicy) -> Self {
        Self::start_worker(conversation, policy, None)
    }

    fn start_worker(
        conversation: PrinterConversation,
        policy: PrinterOutputPolicy,
        replay: Option<ReplayReader>,
    ) -> Self {
        let (state_sender, state) = watch::channel(PrinterState::Starting);
        let (startup_sender, startup) = watch::channel(None);
        let (reports, jobs) = mpsc::channel(1);
        let (decisions, commands) = mpsc::channel(1);
        let (stop, stopped) = oneshot::channel();
        let owner = Arc::new(());
        let task = Worker {
            conversation,
            publication: Publication {
                state: state_sender,
                accepted: None,
            },
            retiring_permit: None,
            startup: startup_sender,
            reports,
            commands,
            stopped,
            owner: owner.clone(),
            policy,
        };
        let work = task.run();
        let worker = match replay {
            Some(reader) => tokio::spawn(reader.supervise(work)),
            None => tokio::spawn(work),
        };
        Self {
            owner,
            state,
            startup,
            jobs,
            decisions,
            stop: Some(stop),
            worker: Some(worker),
        }
    }

    /// Snapshot the owner's current printer state.
    pub fn state(&self) -> PrinterState {
        self.state.borrow().clone()
    }

    /// Read the confirmed startup even if a job has superseded the ready state.
    pub fn startup(&self) -> Option<Arc<PrinterStartup>> {
        self.startup.borrow().clone()
    }

    /// Observe the printer without keeping its connection alive.
    pub fn subscribe(&self) -> PrinterUpdates {
        PrinterUpdates(self.state.clone())
    }

    /// Transfer the next report from the bounded delivery slot.
    pub async fn next_job(&mut self) -> Option<PrinterJob> {
        self.jobs.recv().await
    }

    /// A token must still be the awaiting job when queued and again when consumed.
    pub fn submit_decision(
        &self,
        token: PrinterOutputToken,
        decision: PrinterDecision,
    ) -> Result<PendingPrinterDecision, PrinterSubmitError> {
        self.queue_decision(token, decision, Box::new(|| Some(Box::new(()))))
    }

    /// Obtain a permit in the owner task immediately before resolving the held EOJ.
    /// Refusal keeps the EOJ pending. The permit lives through reply completion or stream closure.
    pub fn submit_guarded<P: Send + 'static>(
        &self,
        token: PrinterOutputToken,
        decision: PrinterDecision,
        admit: impl FnOnce() -> Option<P> + Send + 'static,
    ) -> Result<PendingPrinterDecision, PrinterSubmitError> {
        self.queue_decision(
            token,
            decision,
            Box::new(move || admit().map(|permit| Box::new(permit) as DecisionPermit)),
        )
    }

    fn queue_decision(
        &self,
        token: PrinterOutputToken,
        decision: PrinterDecision,
        admit: AdmitDecision,
    ) -> Result<PendingPrinterDecision, PrinterSubmitError> {
        // Keep this synchronous borrow through admission so no request can enter after Resolving.
        let state = self.state.borrow();
        match &*state {
            PrinterState::WaitingForOutput(job) if token.matches(&self.owner, *job) => {}
            PrinterState::Closed(_) => return Err(PrinterSubmitError::Closed),
            _ => return Err(PrinterSubmitError::StaleToken),
        }
        let (response, pending) = oneshot::channel();
        self.decisions
            .try_send(DecisionCommand {
                token,
                decision,
                admit,
                response,
            })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => PrinterSubmitError::Busy,
                mpsc::error::TrySendError::Closed(_) => PrinterSubmitError::Closed,
            })?;
        Ok(PendingPrinterDecision(pending))
    }

    /// A local stop releases the stream and any unresolved output hold.
    pub async fn close(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = self.worker.as_mut() {
            let _ = task.await;
            self.worker = None;
        }
    }
}

struct AcceptedDecision {
    decision: PrinterDecision,
    delivery: PrinterReplyDelivery,
    permit: DecisionPermit,
    response: oneshot::Sender<PrinterDecisionOutcome>,
}
struct Publication {
    state: watch::Sender<PrinterState>,
    accepted: Option<AcceptedDecision>,
}
impl Publication {
    fn replace(&self, state: PrinterState) {
        self.state.send_replace(state);
    }

    fn delivery(&mut self, delivery: PrinterReplyDelivery) {
        if let Some(accepted) = self.accepted.as_mut() {
            accepted.delivery = delivery;
        }
    }

    fn finish(&mut self) {
        if let Some(AcceptedDecision {
            decision,
            delivery,
            permit,
            response,
        }) = self.accepted.take()
        {
            drop(permit);
            let _ = response.send(PrinterDecisionOutcome::Accepted { decision, delivery });
        }
    }
}
impl Drop for Publication {
    fn drop(&mut self) {
        if !matches!(*self.state.borrow(), PrinterState::Closed(_)) {
            self.replace(PrinterState::Closed(PrinterEnd::WorkerStopped));
        }
        self.finish();
    }
}

struct Worker {
    // Drop the stream lease before the publication sends a receipt on task cancellation.
    conversation: PrinterConversation,
    publication: Publication,
    // Admission may acquire a permit just as the held connection needs to retire.
    retiring_permit: Option<DecisionPermit>,
    startup: watch::Sender<Option<Arc<PrinterStartup>>>,
    reports: mpsc::Sender<PrinterJob>,
    commands: mpsc::Receiver<DecisionCommand>,
    stopped: oneshot::Receiver<()>,
    owner: Arc<()>,
    policy: PrinterOutputPolicy,
}

impl Worker {
    async fn run(mut self) {
        let end = match self.drive().await {
            Ok(()) => PrinterEnd::Requested,
            Err(error) => PrinterEnd::Failure(Arc::new(error)),
        };
        self.publication.replace(PrinterState::Closed(end));
        self.commands.close();
        self.reject_queued();
        if let Err(error) = self.conversation.close().await {
            self.publication
                .replace(PrinterState::Closed(PrinterEnd::Failure(Arc::new(
                    error.into(),
                ))));
        }
        drop(self.retiring_permit.take());
        self.publication.finish();
    }

    fn reject_queued(&mut self) {
        while let Ok(command) = self.commands.try_recv() {
            let _ = command.response.send(PrinterDecisionOutcome::NotAccepted);
        }
    }

    async fn drive(&mut self) -> Result<(), PrinterSessionError> {
        let mut ready = PrinterState::Starting;
        let mut count = 0u64;
        loop {
            let notice = tokio::select! {
                biased;
                _ = &mut self.stopped => return Ok(()),
                notice = self.conversation.receive() => notice?,
            };
            let decoded = match notice {
                PrinterNotice::Startup(startup) => {
                    ready = match startup {
                        PrinterStartup::Ready { .. } => {
                            let startup = Arc::new(startup);
                            self.startup.send_replace(Some(startup.clone()));
                            PrinterState::Ready(startup)
                        }
                        PrinterStartup::AwaitingDeviceRequest => {
                            PrinterState::AwaitingDeviceRequest
                        }
                    };
                    self.publication.replace(ready.clone());
                    continue;
                }
                PrinterNotice::Job(decoded) => decoded,
            };
            count = count
                .checked_add(1)
                .ok_or(PrinterSessionError::JobIdExhausted)?;
            let id = PrinterJobId(count);
            let permit = self
                .reports
                .clone()
                .try_reserve_owned()
                .map_err(|error| match error {
                    mpsc::error::TrySendError::Full(_) => PrinterSessionError::ReportQueueFull,
                    mpsc::error::TrySendError::Closed(_) => {
                        PrinterSessionError::ReportReceiverClosed
                    }
                })?;
            if let PrinterOutputPolicy::Confirm {
                timeout,
                max_held_events,
                max_held_bytes,
            } = self.policy
                && decoded.end == PrinterJobEnd::EndOfJob
            {
                let mut held = self
                    .conversation
                    .begin_hold(max_held_events.get(), max_held_bytes.get())?;
                let deadline = Instant::now() + timeout;
                let token = PrinterOutputToken {
                    owner: self.owner.clone(),
                    job: id,
                };
                self.publication.replace(PrinterState::WaitingForOutput(id));
                permit.send(PrinterJob {
                    id,
                    decoded,
                    reply: PrinterJobReply::Awaiting(token),
                });
                loop {
                    let command = tokio::select! {
                        biased;
                        _ = &mut self.stopped => return Ok(()),
                        _ = time::sleep_until(deadline) => return Err(PrinterSessionError::ConfirmationTimeout),
                        observed = self.conversation.observe_hold(&mut held, deadline) => {
                            if matches!(observed, Err(PrinterConnectionError::Timeout)) && Instant::now() >= deadline {
                                return Err(PrinterSessionError::ConfirmationTimeout);
                            }
                            observed?;
                            continue;
                        },
                        command = self.commands.recv() => command,
                    };
                    let Some(command) = command else {
                        return Ok(());
                    };
                    let permit =
                        if Instant::now() < deadline && command.token.matches(&self.owner, id) {
                            (command.admit)()
                        } else {
                            None
                        };
                    // A contended admission must not extend the host's confirmation deadline.
                    if Instant::now() >= deadline {
                        // Keep this unaccepted command until the terminal state has been published.
                        self.retiring_permit = permit;
                        self.publication
                            .replace(PrinterState::Closed(PrinterEnd::Failure(Arc::new(
                                PrinterSessionError::ConfirmationTimeout,
                            ))));
                        let _ = command.response.send(PrinterDecisionOutcome::NotAccepted);
                        return Err(PrinterSessionError::ConfirmationTimeout);
                    }
                    if !matches!(
                        self.stopped.try_recv(),
                        Err(oneshot::error::TryRecvError::Empty)
                    ) {
                        self.retiring_permit = permit;
                        self.publication
                            .replace(PrinterState::Closed(PrinterEnd::Requested));
                        let _ = command.response.send(PrinterDecisionOutcome::NotAccepted);
                        return Ok(());
                    }
                    let Some(permit) = permit else {
                        let _ = command.response.send(PrinterDecisionOutcome::NotAccepted);
                        continue;
                    };
                    self.publication.accepted = Some(AcceptedDecision {
                        decision: command.decision,
                        delivery: PrinterReplyDelivery::NotSent,
                        permit,
                        response: command.response,
                    });
                    self.publication.replace(PrinterState::ResolvingOutput(id));
                    self.reject_queued();
                    break;
                }
                if !self.reply().await? {
                    return Ok(());
                }
                self.publication.replace(ready.clone());
                self.publication.finish();
            } else {
                if !self.reply().await? {
                    return Ok(());
                }
                permit.send(PrinterJob {
                    id,
                    decoded,
                    reply: PrinterJobReply::Flushed,
                });
            }
        }
    }

    async fn reply(&mut self) -> Result<bool, PrinterConnectionError> {
        let response = tokio::select! {
            biased;
            _ = &mut self.stopped => return Ok(false),
            result = async {
                self.publication.delivery(PrinterReplyDelivery::PossiblySent);
                self.conversation.reply_to_job().await
            } => result,
        };
        let delivery = match &response {
            Ok(()) => PrinterReplyDelivery::Flushed,
            Err(PrinterConnectionError::Transport(error))
                if error.delivery == TransportDelivery::PossiblySent =>
            {
                PrinterReplyDelivery::PossiblySent
            }
            Err(_) => PrinterReplyDelivery::NotSent,
        };
        self.publication.delivery(delivery);
        response.map(|()| true)
    }
}

#[cfg(test)]
mod tests;
