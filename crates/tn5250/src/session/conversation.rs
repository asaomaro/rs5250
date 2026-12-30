//! A conversation leases the stream for one work batch so interrupted work cannot be resumed.
use super::{
    auth::{AuthError, Challenge},
    config::{DisplayOptions, HoldLimits},
    interaction::{
        AidDelivery, AidReceipt, CommandDelivery, DisplayVersion, InputGate, Interaction,
        InteractionReceipt, InteractionRefusal, PendingAid,
    },
    replay::{ReplayReader, ReplayScript},
    trace::TraceCapture,
    transport::{Transport, TransportConfig, TransportDelivery, TransportError, TransportFailure},
};
use crate::{
    Bytes, WireLimits,
    datastream::{
        DisplayConfig, DisplayState,
        apply::{Applied, Progress},
        effects::{AidEffects, Effect, PendingAidId},
        error::{DisplayError, DisplayResource},
        input::InputStatus,
        limits::DisplayLimits,
        query_reply::{DisplayCapabilities, query_reply, query_reply_gds_len},
    },
    protocol::gds::{self, RecordOptions},
    screen::model::Screen,
    telnet::{
        engine::{TelnetEngine, WireEvent},
        nvt_text::{NvtCursor, nvt_text_to_wtd},
        startup::{codes, parse_startup_response},
    },
    terminal_type::ScreenSize,
};
use std::{collections::VecDeque, fmt, sync::Arc, time::Duration};
use tokio::time::{self, Instant};

const READ_BYTES: usize = 8192;
const STARTUP_CONFIRMATION: u8 = 0x80;
const STARTUP_WITH_DIAGNOSTIC: u8 = 0x90;
const TERMINATION: u8 = 0x40;
const OUTPUT_ONLY: u8 = 2;

/// Conversation failures contain closed diagnostic categories and no peer-provided messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationError {
    Transport(TransportError),
    Display(DisplayError),
    Wire,
    Timeout,
    Authentication(AuthError),
    InvalidStartup,
    DeviceInUse,
    StartupRejected,
    PeerTerminated,
    IncompleteWire,
    HeldLimit,
    VersionLimit,
    ModeInterrupted,
    InputRevoked,
    Closed,
}
impl fmt::Display for ConversationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TN5250 conversation: {self:?}")
    }
}
impl std::error::Error for ConversationError {}
impl From<TransportError> for ConversationError {
    fn from(error: TransportError) -> Self {
        Self::Transport(error)
    }
}
impl From<DisplayError> for ConversationError {
    fn from(error: DisplayError) -> Self {
        Self::Display(error)
    }
}

/// Banner text is read-only and does not consume the first 5250 record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presentation {
    Negotiating,
    Banner,
    Display,
}

/// One committed, masked display update after the replies in its wire batch have flushed.
#[derive(Debug)]
pub struct DisplayUpdate {
    pub version: Option<DisplayVersion>,
    pub screen: Screen,
    pub status: InputStatus,
    pub input_fields: Box<[crate::datastream::input::FieldInputInfo]>,
    pub ccsid: u32,
    pub progress: Progress,
    pub aid: AidEffects,
}

/// Notifications are folded into a fixed-size state independently of a consumer's pace.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Indicators {
    pub alarm_count: u64,
    pub message_waiting: bool,
    pub error_message: bool,
}

/// No display update means this successful batch did not publish a new snapshot.
pub struct Received {
    pub presentation: Presentation,
    pub display: Option<Arc<DisplayUpdate>>,
    pub indicators: Indicators,
}

/// Accepted interactions include both the current publication and the action's own result.
pub enum InteractionResult {
    Applied {
        received: Received,
        receipt: InteractionReceipt,
    },
    Refused(InteractionRefusal),
}

/// A read step is safe to cancel separately from dispatch, which may already own output.
pub(super) struct ReadChunk {
    bytes: [u8; READ_BYTES],
    length: usize,
    read_at: Instant,
}

pub struct Conversation {
    active: Option<Active>,
}

struct Active {
    transport: Transport,
    state: State,
}

struct State {
    wire: TelnetEngine,
    wire_limits: WireLimits,
    display_limits: DisplayLimits,
    capabilities: DisplayCapabilities,
    display: DisplayState,
    banner: Option<(DisplayState, NvtCursor)>,
    auth: Option<Challenge>,
    indicators: Indicators,
    presentation: Presentation,
    record_mode: bool,
    startup_confirmed: bool,
    startup_deadline: Option<Instant>,
    identity: Arc<()>,
    revision: u64,
    current: Option<Arc<DisplayUpdate>>,
    progress: Progress,
    held: VecDeque<Bytes>,
    held_bytes: usize,
    hold_limits: HoldLimits,
    pending_aid: Option<PendingAid>,
    incomplete_since: Option<Instant>,
}

impl Conversation {
    /// Validate the entire display declaration before opening a socket.
    pub async fn connect(
        transport: &TransportConfig,
        options: DisplayOptions,
        deadline: Instant,
    ) -> Result<Self, ConversationError> {
        let (conversation, ()) = Self::connect_using(options, deadline, async |deadline| {
            Ok((transport.open(deadline).await?, ()))
        })
        .await?;
        Ok(conversation)
    }

    /// Open the normal conversation with fixed diagnostics for this connection only.
    pub async fn connect_traced(
        transport: &TransportConfig,
        options: DisplayOptions,
        deadline: Instant,
        capture: TraceCapture,
    ) -> Result<Self, ConversationError> {
        let (conversation, ()) = Self::connect_using(options, deadline, async move |deadline| {
            Ok((transport.open_traced(deadline, capture).await?, ()))
        })
        .await?;
        Ok(conversation)
    }

    pub(super) async fn open_replay(
        options: DisplayOptions,
        deadline: Instant,
        script: ReplayScript,
        capture: Option<TraceCapture>,
    ) -> Result<(Self, ReplayReader), ConversationError> {
        Self::connect_using(options, deadline, async move |_| {
            Ok(Transport::open_replay(script, capture))
        })
        .await
    }

    async fn connect_using<T>(
        options: DisplayOptions,
        deadline: Instant,
        open: impl AsyncFnOnce(Instant) -> Result<(Transport, T), TransportError>,
    ) -> Result<(Self, T), ConversationError> {
        let hold_limits = options.hold_limits;
        let pointer_click_interval = options.pointer_click_interval;
        if hold_limits.bytes > 16 * 1024 * 1024 {
            return Err(ConversationError::HeldLimit);
        }
        let (capabilities, wire_limits, display_limits, wire, auth) = options.prepare();
        if wire_limits.max_input_bytes == 0 {
            return Err(ConversationError::Wire);
        }
        let mut display = DisplayState::new(
            DisplayConfig {
                ccsid: capabilities.ccsid,
                alternate: capabilities.alternate,
            },
            display_limits,
        )?;
        display.set_pointer_click_interval(pointer_click_interval);
        let wire = TelnetEngine::new(wire, wire_limits)
            .map_err(|_| ConversationError::Wire)?
            .with_record_mode_events();
        let (transport, extra) = open(deadline).await?;
        let conversation = Self {
            active: Some(Active {
                transport,
                state: State {
                    wire,
                    wire_limits,
                    display_limits,
                    capabilities,
                    display,
                    banner: None,
                    auth,
                    indicators: Indicators::default(),
                    presentation: Presentation::Negotiating,
                    record_mode: false,
                    startup_confirmed: false,
                    startup_deadline: Some(deadline),
                    identity: Arc::new(()),
                    revision: 0,
                    current: None,
                    progress: Progress::Complete,
                    held: VecDeque::new(),
                    held_bytes: 0,
                    hold_limits,
                    pending_aid: None,
                    incomplete_since: None,
                },
            }),
        };
        Ok((conversation, extra))
    }

    /// This value has no live stream after any fatal error or interruption during a batch.
    pub fn is_closed(&self) -> bool {
        self.active.is_none()
    }

    /// Return a current snapshot only while the conversation still owns its stream.
    pub fn current(&self) -> Option<Arc<DisplayUpdate>> {
        self.active.as_ref()?.state.current.clone()
    }

    /// Dispatch one bounded chunk in wire order or publish a due pointer gesture.
    /// Interrupting a read before it consumes bytes is safe. Interrupting dispatch closes the conversation.
    pub async fn receive(&mut self, deadline: Instant) -> Result<Received, ConversationError> {
        let until = self
            .active
            .as_ref()
            .and_then(|active| active.state.limit_deadline(Some(deadline)))
            .unwrap_or(deadline);
        if let Some((at, origin)) = self.pointer_deadline().filter(|(at, _)| *at < until) {
            tokio::select! {
                biased;
                _ = time::sleep_until(at) => {
                    if let Some(received) = self.expire_pointer(origin, deadline).await? {
                        return Ok(received);
                    }
                }
                chunk = self.read_chunk(Some(deadline)) => return self.dispatch_chunk(chunk, deadline).await,
            }
        }
        let chunk = self.read_chunk(Some(deadline)).await;
        self.dispatch_chunk(chunk, deadline).await
    }

    /// Return the earliest outstanding lifetime before selecting a read or input.
    pub(super) fn next_deadline(&self, work: Duration) -> Option<Instant> {
        let state = &self.active.as_ref()?.state;
        state.limit_deadline(state.incomplete_since.map(|since| since + work))
    }

    pub(super) fn pointer_deadline(&self) -> Option<(Instant, PendingAidId)> {
        let state = &self.active.as_ref()?.state;
        if state.presentation != Presentation::Display {
            return None;
        }
        let (at, origin) = state.display.next_pointer_deadline()?;
        Some((Instant::from_std(at), origin))
    }

    pub(super) async fn expire_pointer(
        &mut self,
        origin: PendingAidId,
        work_until: Instant,
    ) -> Result<Option<Received>, ConversationError> {
        let mut active = self.active.take().ok_or(ConversationError::Closed)?;
        let deadline = active
            .state
            .limit_deadline(Some(work_until))
            .unwrap_or(work_until);
        ensure_deadline(deadline)?;
        let received = if let Some(applied) = active
            .state
            .display
            .expire_pointer(Instant::now().into_std(), origin)?
        {
            let display = active
                .state
                .forward_effects(&mut active.transport, applied, deadline, None)
                .await?;
            Some(active.state.publish(Some(display))?)
        } else {
            None
        };
        self.active = Some(active);
        Ok(received)
    }

    pub(super) async fn read_chunk(
        &mut self,
        wait_until: Option<Instant>,
    ) -> Result<ReadChunk, ConversationError> {
        let active = self.active.as_mut().ok_or(ConversationError::Closed)?;
        let deadline = active.state.limit_deadline(wait_until);
        let mut bytes = [0; READ_BYTES];
        let capacity = READ_BYTES.min(active.state.wire_limits.max_input_bytes);
        let read = async { Ok(active.transport.read(&mut bytes[..capacity]).await?) };
        let length = match deadline {
            Some(deadline) => until(deadline, read).await?,
            None => read.await?,
        };
        Ok(ReadChunk {
            bytes,
            length,
            read_at: Instant::now(),
        })
    }

    pub(super) async fn dispatch_chunk(
        &mut self,
        chunk: Result<ReadChunk, ConversationError>,
        work_until: Instant,
    ) -> Result<Received, ConversationError> {
        let mut active = self.active.take().ok_or(ConversationError::Closed)?;
        let chunk = match chunk {
            Err(ConversationError::Transport(error))
                if error.failure == TransportFailure::Eof
                    && active.state.wire.has_incomplete_input() =>
            {
                return Err(ConversationError::IncompleteWire);
            }
            result => result?,
        };
        let deadline = active
            .state
            .limit_deadline(Some(work_until))
            .unwrap_or(work_until);
        let result = active
            .state
            .dispatch(
                &mut active.transport,
                &chunk.bytes[..chunk.length],
                chunk.read_at,
                deadline,
            )
            .await?;
        self.active = Some(active);
        Ok(result)
    }

    /// Apply one action against the currently issued display version; stale actions never reach the display owner.
    pub async fn interact(
        &mut self,
        version: &DisplayVersion,
        action: Interaction,
        deadline: Instant,
    ) -> Result<InteractionResult, ConversationError> {
        self.interact_with_gate(version, action, deadline, None)
            .await
    }

    pub(super) async fn interact_with_gate(
        &mut self,
        version: &DisplayVersion,
        action: Interaction,
        deadline: Instant,
        gate: Option<&InputGate>,
    ) -> Result<InteractionResult, ConversationError> {
        let active = self.active.as_ref().ok_or(ConversationError::Closed)?;
        if !active.state.accepts(version) {
            return Ok(InteractionResult::Refused(InteractionRefusal::StaleDisplay));
        }
        let mut active = self.active.take().ok_or(ConversationError::Closed)?;
        let deadline = active
            .state
            .limit_deadline(Some(deadline))
            .unwrap_or(deadline);
        ensure_deadline(deadline)?;
        let result = active
            .state
            .interact(&mut active.transport, action, deadline, gate)
            .await?;
        self.active = Some(active);
        Ok(result)
    }

    /// Ending the local conversation releases its socket and provider, with a bounded TLS shutdown.
    pub async fn close(&mut self, deadline: Instant) -> Result<(), ConversationError> {
        if let Some(Active { transport, state }) = self.active.take() {
            drop(state);
            transport.close(deadline).await?;
        }
        Ok(())
    }
}

impl State {
    fn limit_deadline(&self, deadline: Option<Instant>) -> Option<Instant> {
        deadline
            .into_iter()
            .chain(self.startup_deadline)
            .chain(self.pending_aid.as_ref().map(|aid| aid.deadline))
            .min()
    }

    fn accepts(&self, expected: &DisplayVersion) -> bool {
        self.current
            .as_ref()
            .and_then(|display| display.version.as_ref())
            == Some(expected)
    }

    fn publish(&mut self, display: Option<DisplayUpdate>) -> Result<Received, ConversationError> {
        let display = match display {
            Some(mut display) => {
                if self.presentation == Presentation::Display {
                    self.revision = self
                        .revision
                        .checked_add(1)
                        .ok_or(ConversationError::VersionLimit)?;
                    display.version = Some(DisplayVersion {
                        identity: self.identity.clone(),
                        generation: self.revision,
                    });
                }
                let display = Arc::new(display);
                self.current = Some(display.clone());
                Some(display)
            }
            None => {
                if self.presentation == Presentation::Negotiating {
                    self.current = None;
                }
                None
            }
        };
        Ok(Received {
            presentation: self.presentation,
            display,
            indicators: self.indicators,
        })
    }

    async fn interact(
        &mut self,
        transport: &mut Transport,
        action: Interaction,
        deadline: Instant,
        gate: Option<&InputGate>,
    ) -> Result<InteractionResult, ConversationError> {
        let applied = match action {
            Interaction::Input(action) => self
                .display
                .input_at(action, Instant::now().into_std())
                .map(|result| (result.applied, Some(result.outcome), result.queued_aid)),
            Interaction::CommitDraft(draft) => self
                .display
                .commit_draft(&draft)
                .map(|result| (result.applied, Some(result.outcome), result.queued_aid)),
            Interaction::AcknowledgeMessage => self
                .display
                .acknowledge_message()
                .map(|applied| (applied, None, None)),
        };
        let (applied, outcome, queued) = match applied {
            Ok(value) => value,
            Err(error @ DisplayError::ContinuationFailed { .. }) => return Err(error.into()),
            Err(error) => {
                return Ok(InteractionResult::Refused(InteractionRefusal::Display(
                    error,
                )));
            }
        };
        let receipt = if let Some(id) = queued {
            let (pending, completion) = PendingAid::new(id, deadline, gate.cloned());
            self.pending_aid = Some(pending);
            AidReceipt::Waiting(completion)
        } else if applied.aid.input_record.is_some() {
            AidReceipt::Flushed
        } else {
            AidReceipt::None
        };
        let mut display = self
            .forward_effects(transport, applied, deadline, gate)
            .await?;
        while self.progress == Progress::Complete {
            let Some(next) = self.held.pop_front() else {
                break;
            };
            self.held_bytes -= next.as_slice().len();
            let applied = self.display.apply_record(next.as_slice())?;
            display = self
                .forward_effects(transport, applied, deadline, None)
                .await?;
        }
        ensure_deadline(deadline)?;
        let received = self.publish(Some(display))?;
        let next_version = received
            .display
            .as_ref()
            .and_then(|display| display.version.clone())
            .ok_or(ConversationError::ModeInterrupted)?;
        Ok(InteractionResult::Applied {
            received,
            receipt: InteractionReceipt {
                outcome,
                aid: receipt,
                next_version,
            },
        })
    }

    fn hold(&mut self, record: Bytes) -> Result<(), ConversationError> {
        let size = self
            .held_bytes
            .checked_add(record.as_slice().len())
            .ok_or(ConversationError::HeldLimit)?;
        if self.held.len() >= usize::from(self.hold_limits.records) || size > self.hold_limits.bytes
        {
            return Err(ConversationError::HeldLimit);
        }
        self.held
            .try_reserve(1)
            .map_err(|_| ConversationError::HeldLimit)?;
        self.held.push_back(record);
        self.held_bytes = size;
        Ok(())
    }

    async fn dispatch(
        &mut self,
        transport: &mut Transport,
        bytes: &[u8],
        read_at: Instant,
        deadline: Instant,
    ) -> Result<Received, ConversationError> {
        let mut events = self
            .wire
            .feed(bytes)
            .map_err(|_| ConversationError::Wire)?
            .into_iter();
        let mut display = None;
        while let Some(event) = events.next() {
            ensure_deadline(deadline)?;
            match event {
                WireEvent::Send(bytes) => transport.write(bytes.as_slice(), deadline).await?,
                WireEvent::RecordMode(active) => {
                    if !active
                        && (self.progress != Progress::Complete || self.pending_aid.is_some())
                    {
                        return Err(ConversationError::ModeInterrupted);
                    }
                    if !active {
                        self.display.cancel_pointer_transaction();
                    }
                    self.record_mode = active;
                    self.banner = None;
                    display = None;
                    self.presentation = Presentation::Negotiating;
                }
                WireEvent::NvtText(bytes) => {
                    display = Some(self.nvt(bytes.as_slice())?);
                    self.presentation = Presentation::Banner;
                }
                WireEvent::Record(bytes) => {
                    for chunk in split_gds_records(bytes) {
                        if self.is_display_record(chunk.as_slice())? {
                            if self.progress != Progress::Complete {
                                self.hold(chunk)?;
                            } else {
                                let applied = self.display.apply_record(chunk.as_slice())?;
                                display = Some(
                                    self.forward_effects(transport, applied, deadline, None)
                                        .await?,
                                );
                                self.presentation = Presentation::Display;
                                self.startup_deadline = None;
                            }
                        }
                    }
                }
                WireEvent::AuthRequest { token, server_seed } => {
                    let provider = self.auth.as_mut().ok_or(ConversationError::Wire)?;
                    let response = until(deadline, async {
                        provider
                            .response(server_seed)
                            .await
                            .map_err(ConversationError::Authentication)
                    })
                    .await?;
                    // The engine defers the unprocessed input after AuthRequest, making it the end of its batch.
                    if events.next().is_some() {
                        return Err(ConversationError::Wire);
                    }
                    events = self
                        .wire
                        .complete_auth(token, response)
                        .map_err(|_| ConversationError::Wire)?
                        .into_iter();
                }
            }
        }
        ensure_deadline(deadline)?;
        // An idle connection may wait indefinitely. A partial wire element starts a separate clock.
        if self.wire.has_incomplete_input() {
            if self.wire.saw_input_boundary() || self.incomplete_since.is_none() {
                self.incomplete_since = Some(read_at);
            }
        } else {
            self.incomplete_since = None;
        }
        self.publish(display)
    }

    /// Miscellaneous GDS flags are before the variable header. F10 confirms these are not raw_flag1.
    fn is_display_record(&mut self, bytes: &[u8]) -> Result<bool, ConversationError> {
        if !self.record_mode {
            return Err(ConversationError::Wire);
        }
        let gds = gds::parse_record(bytes).map_err(|_| ConversationError::Wire)?;
        match (gds.opcode, gds.reserved[0]) {
            (0, TERMINATION) => Err(ConversationError::PeerTerminated),
            (0, STARTUP_CONFIRMATION | STARTUP_WITH_DIAGNOSTIC) => {
                if self.startup_confirmed || self.startup_deadline.is_none() {
                    return Err(ConversationError::InvalidStartup);
                }
                if gds.reserved[0] == STARTUP_CONFIRMATION {
                    if gds.data.len() < 27 {
                        return Err(ConversationError::InvalidStartup);
                    }
                } else {
                    let response =
                        parse_startup_response(bytes).ok_or(ConversationError::InvalidStartup)?;
                    if response.code == [b'8' as u16, b'9' as u16, b'0' as u16, b'2' as u16] {
                        if self.wire.can_retry_device_name() {
                            return Ok(false);
                        }
                        return Err(ConversationError::DeviceInUse);
                    }
                    if !codes::is_success_startup_code(&response.code) {
                        return Err(ConversationError::StartupRejected);
                    }
                }
                self.startup_confirmed = true;
                Ok(false)
            }
            _ => Ok(true),
        }
    }

    /// Banner bytes have their own CP037 conversion and cannot edit a 5250 field or consume startup.
    fn nvt(&mut self, bytes: &[u8]) -> Result<DisplayUpdate, ConversationError> {
        if self.banner.is_none() {
            let display = DisplayState::new(
                DisplayConfig {
                    ccsid: 37,
                    alternate: ScreenSize::Size24x80,
                },
                self.display_limits,
            )?;
            self.banner = Some((display, NvtCursor::default()));
        }
        let (banner, cursor) = self.banner.as_mut().ok_or(ConversationError::Wire)?;
        let wtd = nvt_text_to_wtd(bytes, cursor, 80, 24, &self.wire_limits)
            .map_err(|_| ConversationError::Wire)?;
        let record = gds::build_record(OUTPUT_ONLY, &wtd, RecordOptions::default())
            .map_err(|_| ConversationError::Wire)?;
        let applied = banner.apply_record(&record)?;
        let mut status = applied.status;
        status.locked = true;
        Ok(DisplayUpdate {
            version: None,
            screen: applied.screen,
            status,
            input_fields: banner.input_fields().collect(),
            ccsid: banner.input_ccsid(),
            progress: applied.progress,
            aid: applied.aid,
        })
    }

    async fn forward_effects(
        &mut self,
        transport: &mut Transport,
        applied: Applied,
        deadline: Instant,
        local: Option<&InputGate>,
    ) -> Result<DisplayUpdate, ConversationError> {
        for (index, effect) in applied.effects.into_iter().enumerate() {
            match effect {
                Effect::SendRecord(record) => {
                    let pending = applied
                        .aid
                        .queued_record
                        .filter(|queued| queued.effect == index)
                        .map(|queued| queued.id);
                    let immediate = local.filter(|_| applied.aid.input_record == Some(index));
                    self.send_record(transport, record.as_slice(), deadline, pending, immediate)
                        .await?
                }
                Effect::QueryRequest(kind) => {
                    self.display_limits
                        .check(DisplayResource::ReplyBytes, query_reply_gds_len(kind))?;
                    let record = query_reply(kind, self.capabilities)
                        .map_err(|_| ConversationError::Wire)?;
                    self.send_record(transport, &record, deadline, None, None)
                        .await?;
                }
                Effect::Alarm => {
                    self.indicators.alarm_count = self.indicators.alarm_count.saturating_add(1)
                }
                Effect::MessageWaiting(active) => self.indicators.message_waiting = active,
                Effect::ErrorMessage(active) => self.indicators.error_message = active,
            }
        }
        if self
            .pending_aid
            .as_ref()
            .is_some_and(|pending| Some(pending.id) != applied.aid.pending)
        {
            self.pending_aid.take();
        }
        self.progress = applied.progress;
        Ok(DisplayUpdate {
            version: None,
            screen: applied.screen,
            status: applied.status,
            input_fields: self.display.input_fields().collect(),
            ccsid: self.display.input_ccsid(),
            progress: applied.progress,
            aid: applied.aid,
        })
    }

    async fn send_record(
        &mut self,
        transport: &mut Transport,
        record: &[u8],
        deadline: Instant,
        queued: Option<PendingAidId>,
        immediate: Option<&InputGate>,
    ) -> Result<(), ConversationError> {
        let bytes = self
            .wire
            .send_record(record)
            .map_err(|_| ConversationError::Wire)?;
        if self
            .pending_aid
            .as_ref()
            .is_some_and(|pending| Some(pending.id) == queued)
            && let Some(mut pending) = self.pending_aid.take()
        {
            // The batch can wait on earlier replies. Check this AID at its own write boundary.
            if pending.gate.as_ref().is_some_and(|gate| !gate.allowed()) {
                return Err(ConversationError::InputRevoked);
            }
            pending.begin_write();
            let observation = pending.gate.as_ref().map(|gate| &gate.delivery);
            let result = write_aid(
                transport,
                &bytes,
                deadline.min(pending.deadline),
                observation,
            )
            .await;
            pending.finish(delivery_of(&result));
            result?;
            return Ok(());
        }
        if let Some(gate) = immediate {
            if !gate.allowed() {
                return Err(ConversationError::InputRevoked);
            }
            write_aid(transport, &bytes, deadline, Some(&gate.delivery)).await?;
        } else {
            transport.write(&bytes, deadline).await?;
        }
        Ok(())
    }
}

async fn write_aid(
    transport: &mut Transport,
    bytes: &[u8],
    deadline: Instant,
    observer: Option<&CommandDelivery>,
) -> Result<(), TransportError> {
    if let Some(observer) = observer {
        observer.record(AidDelivery::PossiblySent);
    }
    let result = transport.write(bytes, deadline).await;
    if let Some(observer) = observer {
        observer.record(delivery_of(&result));
    }
    result
}

fn delivery_of(result: &Result<(), TransportError>) -> AidDelivery {
    match result {
        Ok(()) => AidDelivery::Flushed,
        Err(error) if error.delivery == TransportDelivery::NotSent => AidDelivery::NotSent,
        Err(_) => AidDelivery::PossiblySent,
    }
}

fn ensure_deadline(deadline: Instant) -> Result<(), ConversationError> {
    if Instant::now() >= deadline {
        Err(ConversationError::Timeout)
    } else {
        Ok(())
    }
}

async fn until<T>(
    deadline: Instant,
    action: impl Future<Output = Result<T, ConversationError>>,
) -> Result<T, ConversationError> {
    ensure_deadline(deadline)?;
    let result = time::timeout_at(deadline, action)
        .await
        .map_err(|_| ConversationError::Timeout)?;
    ensure_deadline(deadline)?;
    result
}

/// Splits concatenated GDS records carried inside a single Telnet `IAC EOR` frame.
/// If the lengths do not partition the frame cleanly, returns the original frame intact so
/// downstream GDS validation reports the framing error.
fn split_gds_records(bytes: Bytes) -> Vec<Bytes> {
    let raw = bytes.as_slice();
    if raw.len() < 10 {
        return vec![bytes];
    }
    let first_len = usize::from(u16::from_be_bytes([raw[0], raw[1]]));
    if first_len < 10 || first_len >= raw.len() {
        return vec![bytes];
    }
    let mut spans = Vec::new();
    let mut offset = 0;
    while offset < raw.len() {
        if raw.len() - offset < 10 {
            return vec![bytes];
        }
        let len = usize::from(u16::from_be_bytes([raw[offset], raw[offset + 1]]));
        if len < 10 || offset + len > raw.len() {
            return vec![bytes];
        }
        spans.push((offset, offset + len));
        offset += len;
    }
    spans
        .into_iter()
        .map(|(start, end)| Bytes::new(raw[start..end].to_vec()))
        .collect()
}

#[cfg(test)]
mod tests;
