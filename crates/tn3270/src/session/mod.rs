//! Socket-independent TN3270 session. Record effects, presentation generations,
//! and staged IBM i keys are committed in their protocol order.

mod keys;
mod receive;

use std::{fmt, time::Instant};

use ts5250_ebcdic::CodecError;

use crate::{
    datastream::{Aid, FunctionKey, RecordError, submit_aid},
    edit::{EditError, EditKey, EditReason, Editor},
    screen::{Field, ReplyMode, Screen, Size, Snapshot},
    telnet::{Engine, Mode, TelnetError, WireBytes},
    terminal::{HostProfile, TerminalOptions},
};

pub use keys::IbmIKey;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionError {
    Closed,
    WrongMode,
    KeyboardLocked,
    InvalidPosition,
    WorkLimit,
    KeyAlreadyPending,
    InvalidTimeout,
    UnsupportedHostKey,
    Telnet(TelnetError),
    Record(RecordError),
    Edit(EditReason),
}

impl fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, formatter)
    }
}

impl std::error::Error for SessionError {}

/// A socket read may contain confirmed records before a later fatal record.
/// Those events retain their wire order and remain available on failure.
#[derive(Debug, Eq, PartialEq)]
pub struct ReceiveFailure {
    pub error: SessionError,
    pub events: Vec<SessionEvent>,
}

impl fmt::Display for ReceiveFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.error, formatter)
    }
}

impl std::error::Error for ReceiveFailure {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct View {
    pub generation: u64,
    pub mode: Mode,
    pub keyboard_locked: bool,
    pub insert_mode: bool,
    pub pending_key: Option<FunctionKey>,
    pub screen: Snapshot,
}

#[derive(Eq, PartialEq)]
pub enum SessionEvent {
    Send(WireBytes),
    DeferredFunction {
        data: WireBytes,
        function: FunctionKey,
        expires_at: Instant,
    },
    Screen(View),
    Nvt {
        data: WireBytes,
        reset: bool,
    },
    Greeting(u8),
    Alarm,
    FunctionKeyExpired(FunctionKey),
    FunctionKeyInterrupted(FunctionKey),
}

impl fmt::Debug for SessionEvent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send(frame) => formatter.debug_tuple("Send").field(frame).finish(),
            Self::DeferredFunction { data, function, .. } => formatter
                .debug_struct("DeferredFunction")
                .field("data", data)
                .field("function", function)
                .finish_non_exhaustive(),
            Self::Screen(view) => formatter.debug_tuple("Screen").field(view).finish(),
            Self::Nvt { data, reset } => formatter
                .debug_struct("Nvt")
                .field("data", data)
                .field("reset", reset)
                .finish(),
            Self::Greeting(_) => formatter.write_str("Greeting { redacted }"),
            Self::Alarm => formatter.write_str("Alarm"),
            Self::FunctionKeyExpired(key) => formatter
                .debug_tuple("FunctionKeyExpired")
                .field(key)
                .finish(),
            Self::FunctionKeyInterrupted(key) => formatter
                .debug_tuple("FunctionKeyInterrupted")
                .field(key)
                .finish(),
        }
    }
}

#[derive(Clone, Copy)]
struct PendingKey {
    function: FunctionKey,
    expires_at: Instant,
}

pub struct Session {
    engine: Option<Engine>,
    screen: Screen,
    editor: Editor,
    profile: HostProfile,
    extended_stream: bool,
    pending: Option<PendingKey>,
    generation: u64,
}

impl Session {
    pub fn new(options: TerminalOptions) -> Result<Self, CodecError> {
        let ccsid = options.ccsid();
        Ok(Self {
            screen: Screen::new(options.model(), ccsid)?,
            editor: Editor::new(ccsid)?,
            profile: options.profile(),
            extended_stream: options.has_extended_stream(),
            engine: Some(Engine::new(options)),
            pending: None,
            generation: 0,
        })
    }

    pub fn mode(&self) -> Mode {
        self.engine.as_ref().map_or(Mode::Closed, Engine::mode)
    }

    pub fn assigned_device(&self) -> Option<&str> {
        self.engine.as_ref().and_then(Engine::expose_assigned_device)
    }

    pub const fn generation(&self) -> u64 {
        self.generation
    }

    pub fn view(&self) -> View {
        View {
            generation: self.generation,
            mode: self.mode(),
            keyboard_locked: self.screen.keyboard_locked(),
            insert_mode: self.editor.insert,
            pending_key: self.pending.map(|key| key.function),
            screen: self.screen.snapshot(),
        }
    }

    pub fn field_at(&self, position: u16) -> Option<Field> {
        self.screen.field_at(position)
    }

    pub fn set_cursor(&mut self, row: u16, column: u16) -> Result<(), SessionError> {
        self.display_mode()?;
        let position = self
            .screen
            .dimensions()
            .position(row, column)
            .ok_or(SessionError::InvalidPosition)?;
        if self.screen.cursor() != position {
            self.screen.set_cursor(position);
            self.changed();
        }
        Ok(())
    }

    /// A failed string reports its committed prefix. Each scalar takes effect atomically.
    pub fn type_text(&mut self, text: &str) -> Result<usize, EditError> {
        if let Err(error) = self.display_mode() {
            return Err(EditError {
                reason: if error == SessionError::Closed {
                    EditReason::Closed
                } else {
                    EditReason::WrongMode
                },
                applied: 0,
            });
        }
        let result = self.editor.type_text(&mut self.screen, text);
        let applied = result
            .as_ref()
            .map_or_else(|error| error.applied, |count| *count);
        if applied != 0 {
            self.changed();
        }
        result
    }

    pub fn edit(&mut self, key: EditKey) -> Result<(), SessionError> {
        self.display_mode()?;
        if self
            .editor
            .apply_key(&mut self.screen, key)
            .map_err(SessionError::Edit)?
        {
            self.changed();
        }
        Ok(())
    }

    pub fn send_aid(&mut self, aid: Aid) -> Result<WireBytes, SessionError> {
        self.display_mode()?;
        if self.pending.is_some() {
            return Err(SessionError::KeyAlreadyPending);
        }
        let frame = self.queue_aid(aid)?;
        self.changed();
        Ok(frame)
    }

    fn queue_aid(&mut self, aid: Aid) -> Result<WireBytes, SessionError> {
        let mut staged = self.screen.clone();
        let data = submit_aid(&mut staged, aid).ok_or(SessionError::KeyboardLocked)?;
        let frame = self
            .engine()?
            .encode_display(data.expose())
            .map_err(SessionError::Telnet)?;
        self.screen = staged;
        self.editor.insert = false;
        Ok(frame)
    }

    pub fn send_nvt(&self, data: &[u8]) -> Result<WireBytes, SessionError> {
        self.engine()?
            .encode_nvt(data)
            .map_err(SessionError::Telnet)
    }

    /// Confirm the incoming byte stream ended at a Telnet record boundary.
    pub fn finish(&mut self) -> Result<(), SessionError> {
        let engine = self.engine.take().ok_or(SessionError::Closed)?;
        self.retire();
        engine.finish().map_err(SessionError::Telnet)
    }

    pub fn close(&mut self) {
        if self.engine.is_some() {
            self.retire();
        }
    }

    fn retire(&mut self) {
        self.engine = None;
        self.pending = None;
        self.reset_display();
        self.changed();
    }

    fn reset_display(&mut self) {
        self.screen.erase(Size::Primary);
        self.screen.keyboard_locked = true;
        self.screen.reply_mode = ReplyMode::Field;
        self.screen.query_pending = false;
        self.screen.aid = 0x60;
        self.editor.insert = false;
    }

    fn changed(&mut self) {
        self.generation = self.generation.saturating_add(1);
    }

    fn engine(&self) -> Result<&Engine, SessionError> {
        self.engine.as_ref().ok_or(SessionError::Closed)
    }

    fn display_mode(&self) -> Result<(), SessionError> {
        match self.mode() {
            Mode::Basic3270 | Mode::Extended3270 => Ok(()),
            Mode::Closed => Err(SessionError::Closed),
            _ => Err(SessionError::WrongMode),
        }
    }
}

#[cfg(test)]
mod tests;
