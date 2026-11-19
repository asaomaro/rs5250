//! A conversation leases the stream for one work batch so interrupted work cannot be resumed.
use super::{
    auth::{AuthError, Challenge},
    config::DisplayOptions,
    transport::{Transport, TransportConfig, TransportError},
};
use crate::{
    WireLimits,
    datastream::{
        DisplayConfig, DisplayState,
        apply::{Applied, Progress},
        effects::{AidEffects, Effect},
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
use std::fmt;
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
pub struct DisplayUpdate {
    pub screen: Screen,
    pub status: InputStatus,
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
    pub display: Option<DisplayUpdate>,
    pub indicators: Indicators,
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
}

impl Conversation {
    /// Validate the entire display declaration before opening a socket.
    pub async fn connect(
        transport: &TransportConfig,
        options: DisplayOptions,
        deadline: Instant,
    ) -> Result<Self, ConversationError> {
        let (capabilities, wire_limits, display_limits, wire, auth) = options.prepare();
        let display = DisplayState::new(
            DisplayConfig {
                ccsid: capabilities.ccsid,
                alternate: capabilities.alternate,
            },
            display_limits,
        )?;
        let wire = TelnetEngine::new(wire, wire_limits)
            .map_err(|_| ConversationError::Wire)?
            .with_record_mode_events();
        let transport = transport.open(deadline).await?;
        Ok(Self {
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
                },
            }),
        })
    }

    /// This value has no live stream after any fatal error or interruption during a batch.
    pub fn is_closed(&self) -> bool {
        self.active.is_none()
    }

    /// Read a bounded chunk and dispatch its events in wire order. An interrupted read with no
    /// bytes consumed is safe to abandon. An interrupted dispatch consumes the entire conversation.
    pub async fn receive(&mut self, deadline: Instant) -> Result<Received, ConversationError> {
        let active = self.active.as_mut().ok_or(ConversationError::Closed)?;
        let deadline = active
            .state
            .startup_deadline
            .map_or(deadline, |startup| deadline.min(startup));
        let mut bytes = [0; READ_BYTES];
        let length = READ_BYTES.min(active.state.wire_limits.max_input_bytes);
        if length == 0 {
            self.active = None;
            return Err(ConversationError::Wire);
        }
        let outcome = until(deadline, async {
            Ok(active.transport.read(&mut bytes[..length]).await?)
        })
        .await;
        let mut active = self.active.take().ok_or(ConversationError::Closed)?;
        let count = outcome?;
        let result = active
            .state
            .dispatch(&mut active.transport, &bytes[..count], deadline)
            .await?;
        self.active = Some(active);
        Ok(result)
    }

    /// Ending the local conversation releases its socket and provider, with a bounded TLS shutdown.
    pub async fn close(&mut self, deadline: Instant) -> Result<(), ConversationError> {
        if let Some(active) = self.active.take() {
            active.transport.close(deadline).await?;
        }
        Ok(())
    }
}

impl State {
    async fn dispatch(
        &mut self,
        transport: &mut Transport,
        bytes: &[u8],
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
                    if let Some(applied) = self.record(bytes.as_slice())? {
                        display = Some(self.forward_effects(transport, applied, deadline).await?);
                        self.presentation = Presentation::Display;
                        self.startup_deadline = None;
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
        Ok(Received {
            presentation: self.presentation,
            display,
            indicators: self.indicators,
        })
    }

    /// Miscellaneous GDS flags are before the variable header. F10 confirms these are not raw_flag1.
    fn record(&mut self, bytes: &[u8]) -> Result<Option<Applied>, ConversationError> {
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
                            return Ok(None);
                        }
                        return Err(ConversationError::DeviceInUse);
                    }
                    if !codes::is_success_startup_code(&response.code) {
                        return Err(ConversationError::StartupRejected);
                    }
                }
                self.startup_confirmed = true;
                Ok(None)
            }
            _ => Ok(Some(self.display.apply_record(bytes)?)),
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
            screen: applied.screen,
            status,
            progress: applied.progress,
            aid: applied.aid,
        })
    }

    async fn forward_effects(
        &mut self,
        transport: &mut Transport,
        applied: Applied,
        deadline: Instant,
    ) -> Result<DisplayUpdate, ConversationError> {
        for effect in applied.effects {
            match effect {
                Effect::SendRecord(record) => {
                    self.send_record(transport, record.as_slice(), deadline)
                        .await?
                }
                Effect::QueryRequest(kind) => {
                    self.display_limits
                        .check(DisplayResource::ReplyBytes, query_reply_gds_len(kind))?;
                    let record = query_reply(kind, self.capabilities)
                        .map_err(|_| ConversationError::Wire)?;
                    self.send_record(transport, &record, deadline).await?;
                }
                Effect::Alarm => {
                    self.indicators.alarm_count = self.indicators.alarm_count.saturating_add(1)
                }
                Effect::MessageWaiting(active) => self.indicators.message_waiting = active,
                Effect::ErrorMessage(active) => self.indicators.error_message = active,
            }
        }
        Ok(DisplayUpdate {
            screen: applied.screen,
            status: applied.status,
            progress: applied.progress,
            aid: applied.aid,
        })
    }

    async fn send_record(
        &self,
        transport: &mut Transport,
        record: &[u8],
        deadline: Instant,
    ) -> Result<(), ConversationError> {
        let bytes = self
            .wire
            .send_record(record)
            .map_err(|_| ConversationError::Wire)?;
        transport.write(&bytes, deadline).await?;
        Ok(())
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

#[cfg(test)]
mod tests;
