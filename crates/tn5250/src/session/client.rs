//! One application session owns one task and one latest publication. Commands are admitted without waiting.
use super::{
    config::DisplayOptions,
    conversation::{
        Conversation, ConversationError, DisplayUpdate, Indicators, InteractionResult,
        Presentation, Received,
    },
    interaction::{
        Admission, AidPublication, AidReceipt, CommandDelivery, DisplayVersion, InputGate,
        Interaction, InteractionReceipt, InteractionRefusal,
    },
    replay::{ReplayReader, ReplayScript},
    trace::TraceCapture,
    transport::TransportConfig,
};
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
    time::{Instant, sleep_until},
};

/// Startup, admitted work and local shutdown use independent monotonic budgets.
#[derive(Debug, Clone, Copy)]
pub struct SessionTiming {
    pub(crate) startup: Duration,
    pub(crate) work: Duration,
    pub(crate) close: Duration,
}
impl SessionTiming {
    /// Reject durations that cannot represent a useful bounded operation.
    pub fn new(startup: Duration, work: Duration, close: Duration) -> Option<Self> {
        if [startup, work, close]
            .into_iter()
            .any(|duration| duration.is_zero() || duration > Duration::from_secs(86_400))
        {
            return None;
        }
        Some(Self {
            startup,
            work,
            close,
        })
    }
}
impl Default for SessionTiming {
    fn default() -> Self {
        Self {
            startup: Duration::from_secs(20),
            work: Duration::from_secs(15),
            close: Duration::from_secs(2),
        }
    }
}

/// An end reason describes the local owner and its communication outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEnd {
    Requested,
    Failure(ConversationError),
    WorkerStopped,
}

/// A terminal state carries no stale display or input authority.
#[derive(Debug, Clone)]
pub enum SessionState {
    Live {
        presentation: Presentation,
        display: Option<Arc<DisplayUpdate>>,
        indicators: Indicators,
    },
    Closed(SessionEnd),
}

/// A subscription owns no borrow of the watch slot, even while its caller awaits other work.
pub struct SessionUpdates(watch::Receiver<SessionState>);
impl SessionUpdates {
    /// Clone the latest available state without exposing the watch lock.
    pub fn latest(&self) -> SessionState {
        self.0.borrow().clone()
    }

    /// Return the newest unseen state. Slow consumers do not accumulate a history.
    pub async fn changed(&mut self) -> Option<SessionState> {
        self.0.changed().await.ok()?;
        Some(self.0.borrow_and_update().clone())
    }
}

/// A saturated queue is reported immediately so callers decide when to request another action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitError {
    Busy,
    Closed,
}

/// A command that did not run differs from one interrupted while it may have produced output.
#[derive(Debug)]
pub enum CommandOutcome {
    Applied(InteractionReceipt),
    Refused(InteractionRefusal),
    Failed(ConversationError),
    NotStarted,
    Interrupted,
}

pub struct PendingCommand {
    result: oneshot::Receiver<CommandOutcome>,
    delivery: CommandDelivery,
}
impl PendingCommand {
    /// Wait for the local outcome. Dropping the wait does not retract an admitted command.
    pub async fn wait(self) -> CommandOutcome {
        self.result.await.unwrap_or(CommandOutcome::Interrupted)
    }

    /// Read separately from the reply so cancellation cannot conflate admission with delivery.
    pub fn delivery(&self) -> CommandDelivery {
        self.delivery.clone()
    }
}

/// Owns an application-grade TN5250 display session in the caller's Tokio runtime.
pub struct DisplaySession {
    commands: mpsc::Sender<Command>,
    state: watch::Receiver<SessionState>,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
    work: Duration,
}

struct Command {
    version: DisplayVersion,
    action: Interaction,
    deadline: Instant,
    result: oneshot::Sender<CommandOutcome>,
    gate: InputGate,
}

impl DisplaySession {
    /// Open and own one socket. Watch the state to observe initial 5250 negotiation and display.
    pub async fn connect(
        transport: &TransportConfig,
        options: DisplayOptions,
        timing: SessionTiming,
    ) -> Result<Self, ConversationError> {
        let conversation =
            Conversation::connect(transport, options, Instant::now() + timing.startup).await?;
        Ok(Self::start(conversation, timing))
    }

    /// Open a normal session and record fixed diagnostics for this connection.
    pub async fn connect_traced(
        transport: &TransportConfig,
        options: DisplayOptions,
        timing: SessionTiming,
        capture: TraceCapture,
    ) -> Result<Self, ConversationError> {
        let deadline = Instant::now() + timing.startup;
        let conversation =
            Conversation::connect_traced(transport, options, deadline, capture).await?;
        Ok(Self::start(conversation, timing))
    }

    /// Run the normal display worker against a bounded synthetic peer.
    pub async fn open_replay(
        options: DisplayOptions,
        timing: SessionTiming,
        script: ReplayScript,
        capture: Option<TraceCapture>,
    ) -> Result<(Self, ReplayReader), ConversationError> {
        let deadline = Instant::now() + timing.startup;
        let (conversation, reader) =
            Conversation::open_replay(options, deadline, script, capture).await?;
        Ok((
            Self::start_worker(conversation, timing, Some(reader.clone())),
            reader,
        ))
    }

    pub(super) fn start(conversation: Conversation, timing: SessionTiming) -> Self {
        Self::start_worker(conversation, timing, None)
    }

    fn start_worker(
        conversation: Conversation,
        timing: SessionTiming,
        replay: Option<ReplayReader>,
    ) -> Self {
        let (commands, receive) = mpsc::channel(1);
        let (state, subscriber) = watch::channel(SessionState::Live {
            presentation: Presentation::Negotiating,
            display: None,
            indicators: Indicators::default(),
        });
        let (stop, stop_rx) = oneshot::channel();
        let owner = Worker {
            conversation,
            publication: Publication { state, aid: None },
        };
        let work = run(owner, receive, stop_rx, timing);
        let task = match replay {
            Some(reader) => tokio::spawn(reader.supervise(work)),
            None => tokio::spawn(work),
        };
        Self {
            commands,
            state: subscriber,
            stop: Some(stop),
            task: Some(task),
            work: timing.work,
        }
    }

    /// The latest view is cloned by ownership, without retaining an event history.
    pub fn state(&self) -> SessionState {
        self.state.borrow().clone()
    }

    /// Observe the latest state and terminal result without owning the session.
    pub fn subscribe(&self) -> SessionUpdates {
        SessionUpdates(self.state.clone())
    }

    /// Queue at most one waiting action against the supplied version.
    pub fn submit(
        &self,
        version: DisplayVersion,
        action: Interaction,
    ) -> Result<PendingCommand, SubmitError> {
        self.queue(version, action, None)
    }

    /// Check external admission in the worker before beginning interaction or sending a deferred AID.
    /// A refused command has no effects. Refusing a deferred AID retires the connection to settle it.
    pub fn submit_guarded(
        &self,
        version: DisplayVersion,
        action: Interaction,
        admit: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Result<PendingCommand, SubmitError> {
        self.queue(version, action, Some(Arc::new(admit)))
    }

    fn queue(
        &self,
        version: DisplayVersion,
        action: Interaction,
        admission: Option<Admission>,
    ) -> Result<PendingCommand, SubmitError> {
        if matches!(*self.state.borrow(), SessionState::Closed(_)) {
            return Err(SubmitError::Closed);
        }
        let (result, pending) = oneshot::channel();
        let delivery = CommandDelivery::default();
        self.commands
            .try_send(Command {
                version,
                action,
                deadline: Instant::now() + self.work,
                result,
                gate: InputGate {
                    admission,
                    delivery: delivery.clone(),
                },
            })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => SubmitError::Busy,
                mpsc::error::TrySendError::Closed(_) => SubmitError::Closed,
            })?;
        Ok(PendingCommand {
            result: pending,
            delivery,
        })
    }

    /// Explicit close waits for local resource release. Dropping the session requests the same stop.
    pub async fn close(&mut self) {
        self.request_close();
        self.wait_closed().await;
    }

    fn request_close(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }

    /// Request immediate abort. Await `wait_closed` before treating the socket as released.
    pub fn abort(&mut self) {
        self.request_close();
        if let Some(task) = &self.task {
            task.abort();
        }
    }

    /// Join the worker without losing its handle if this wait is cancelled.
    pub async fn wait_closed(&mut self) {
        if let Some(task) = self.task.as_mut() {
            let _ = task.await;
            self.task = None;
        }
    }
}

struct Publication {
    state: watch::Sender<SessionState>,
    aid: Option<AidPublication>,
}
impl Publication {
    fn update(&mut self, received: Received, conversation: &Conversation) {
        self.state.send_replace(SessionState::Live {
            presentation: received.presentation,
            display: conversation.current(),
            indicators: received.indicators,
        });
        self.release_aid();
    }

    fn close(&mut self, reason: SessionEnd) {
        self.state.send_replace(SessionState::Closed(reason));
        self.release_aid();
    }

    fn release_aid(&mut self) {
        if self.aid.as_mut().is_some_and(AidPublication::release_ready) {
            self.aid = None;
        }
    }
}
impl Drop for Publication {
    fn drop(&mut self) {
        if !matches!(*self.state.borrow(), SessionState::Closed(_)) {
            self.close(SessionEnd::WorkerStopped);
        } else {
            self.release_aid();
        }
    }
}

struct Worker {
    // Struct field drop order settles the inner result before publishing an abort and releasing it.
    conversation: Conversation,
    publication: Publication,
}

async fn run(
    mut owner: Worker,
    mut commands: mpsc::Receiver<Command>,
    mut stop: oneshot::Receiver<()>,
    timing: SessionTiming,
) {
    let Worker {
        conversation,
        publication,
    } = &mut owner;
    let (end, terminal_command) = loop {
        let next_deadline = conversation.next_deadline(timing.work);
        if next_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            break (SessionEnd::Failure(ConversationError::Timeout), None);
        }
        // A ready pointer deadline wins over a new input. TCP reads and ordinary commands retain fair selection.
        #[allow(
            clippy::large_enum_variant,
            reason = "keep the bounded transport read inline without allocating per chunk"
        )]
        enum Event {
            Pointer(crate::datastream::effects::PendingAidId),
            Command(Option<Command>),
            Read(Result<super::conversation::ReadChunk, ConversationError>),
        }
        let pointer = conversation.pointer_deadline();
        let event = tokio::select! {
            biased;
            _ = &mut stop => break (SessionEnd::Requested, None),
            Some(origin) = async {
                if let Some((at, origin)) = pointer {
                    sleep_until(at).await;
                    Some(origin)
                } else {
                    None
                }
            }, if pointer.is_some() => Event::Pointer(origin),
            other = async {
                tokio::select! {
                    command = commands.recv() => Event::Command(command),
                    read = conversation.read_chunk(next_deadline) => Event::Read(read),
                }
            } => other,
        };
        match event {
            Event::Pointer(origin) => {
                let local_deadline = Instant::now() + timing.work;
                let deadline =
                    next_deadline.map_or(local_deadline, |deadline| local_deadline.min(deadline));
                let result = tokio::select! {
                    biased;
                    _ = &mut stop => break (SessionEnd::Requested, None),
                    result = conversation.expire_pointer(origin, deadline) => result,
                };
                match result {
                    Ok(Some(received)) => publication.update(received, conversation),
                    Ok(None) => {}
                    Err(error) => break (SessionEnd::Failure(error), None),
                }
            }
            Event::Command(command) => {
                let Some(command) = command else {
                    break (SessionEnd::Requested, None);
                };
                if Instant::now() >= command.deadline {
                    let _ = command.result.send(CommandOutcome::NotStarted);
                    continue;
                }
                if !command.gate.allowed() {
                    let _ = command.result.send(CommandOutcome::NotStarted);
                    continue;
                }
                let deadline = next_deadline
                    .map_or(command.deadline, |deadline| command.deadline.min(deadline));
                let result = tokio::select! {
                    biased;
                    _ = &mut stop => {
                        break (SessionEnd::Requested, Some((command.result, CommandOutcome::Interrupted)));
                    }
                    result = conversation.interact_with_gate(&command.version, command.action, deadline, Some(&command.gate)) => result,
                };
                let outcome = match result {
                    Ok(InteractionResult::Applied {
                        received,
                        mut receipt,
                    }) => {
                        publication.update(received, conversation);
                        if let AidReceipt::Waiting(completion) = receipt.aid {
                            // Replacing a waiter in the conversation settles its predecessor during this batch.
                            let (outward, gate) = completion.after_publication();
                            publication.aid = Some(gate);
                            receipt.aid = AidReceipt::Waiting(outward);
                            publication.release_aid();
                        }
                        CommandOutcome::Applied(receipt)
                    }
                    Ok(InteractionResult::Refused(refusal)) => CommandOutcome::Refused(refusal),
                    Err(error) => {
                        break (
                            SessionEnd::Failure(error),
                            Some((command.result, CommandOutcome::Failed(error))),
                        );
                    }
                };
                let _ = command.result.send(outcome);
            }
            Event::Read(read) => {
                let local_deadline = Instant::now() + timing.work;
                let deadline =
                    next_deadline.map_or(local_deadline, |deadline| local_deadline.min(deadline));
                let result = tokio::select! {
                    biased;
                    _ = &mut stop => break (SessionEnd::Requested, None),
                    result = conversation.dispatch_chunk(read, deadline) => result,
                };
                match result {
                    Ok(received) => publication.update(received, conversation),
                    Err(error) => break (SessionEnd::Failure(error), None),
                }
            }
        }
    };
    publication.close(end);
    if let Some((result, outcome)) = terminal_command {
        let _ = result.send(outcome);
    }
    commands.close();
    while let Ok(command) = commands.try_recv() {
        let _ = command.result.send(CommandOutcome::NotStarted);
    }
    if let Err(error) = conversation.close(Instant::now() + timing.close).await {
        publication.close(SessionEnd::Failure(error));
    }
    publication.release_aid();
}
