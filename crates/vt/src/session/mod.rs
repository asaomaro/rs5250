//! Pure VT session. One receive block retains its limits while automatic
//! replies are written, and the next wire byte remains unread until resume.

use std::fmt;

use crate::{
    codec::{CodecError, Encoding},
    geometry::Size,
    input::{self, Backspace, InputError, Key, Modifiers, MouseEvent, Prepared},
    parser::{Event as ParserEvent, Parser},
    screen::{ApplyError, Budget, Effect, InvalidHistory, Terminal},
    telnet::{
        ApplicationUnits, Event as TelnetEvent, Options, Pending, Telnet, Warning, WireBytes,
    },
};

pub const MAX_RECEIVE_BYTES: usize = 64 * 1024;
pub const MAX_RECEIVE_EFFECTS: usize = 512;

#[derive(Debug)]
pub struct Config {
    pub size: Size,
    pub encoding: Encoding,
    pub history_rows: usize,
    pub telnet: Options,
    pub backspace: Backspace,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            size: Size::STANDARD,
            encoding: Encoding::Utf8,
            history_rows: 1000,
            telnet: Options::default(),
            backspace: Backspace::Delete,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigError {
    UnsupportedEncoding,
    HistoryLimit,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(output, "VT session configuration failed: {self:?}")
    }
}

impl std::error::Error for ConfigError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault {
    Closed,
    ReceiveLimit,
    EffectLimit,
    WorkLimit,
    Codec(CodecError),
}

impl fmt::Display for Fault {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(output, "VT session stopped: {self:?}")
    }
}

impl std::error::Error for Fault {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Notice {
    Display { generation: u64 },
    Bell,
    TitleChanged,
    Reset { generation: u64 },
    TelnetWarning(Warning),
    TextReplacement,
    PeerClosed,
}

#[derive(Debug)]
pub enum State {
    Reply(WireBytes),
    Complete,
    Failed(Fault),
}

#[derive(Debug)]
pub struct Progress {
    /// Bytes consumed since the preceding call to advance on this block.
    pub consumed: usize,
    pub notices: Vec<Notice>,
    pub state: State,
}

#[derive(Debug)]
pub struct Resized {
    pub notice: Notice,
    pub reply: Option<WireBytes>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PrepareError {
    Closed,
    Input(InputError),
}

impl fmt::Display for PrepareError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(output, "VT session input failed: {self:?}")
    }
}

impl std::error::Error for PrepareError {}

pub struct Session {
    encoding: Encoding,
    backspace: Backspace,
    terminal: Terminal,
    parser: Parser,
    telnet: Telnet,
    generation: u64,
    closed: bool,
}

impl Session {
    /// Validate the presentation and codec before any network operation.
    pub fn new(config: Config) -> Result<Self, ConfigError> {
        let parser = Parser::new(config.encoding).map_err(|_| ConfigError::UnsupportedEncoding)?;
        let terminal = Terminal::new(config.size, config.history_rows)
            .map_err(|InvalidHistory| ConfigError::HistoryLimit)?;
        Ok(Self {
            encoding: config.encoding,
            backspace: config.backspace,
            terminal,
            parser,
            telnet: Telnet::new(config.telnet, config.size),
            generation: 0,
            closed: false,
        })
    }

    /// Borrow the latest presentation and title for explicit display.
    pub const fn terminal(&self) -> &Terminal {
        &self.terminal
    }

    /// A notice's generation identifies the point of change. Only the latest
    /// state is retained and its generation is exposed here.
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    pub const fn is_closed(&self) -> bool {
        self.closed
    }

    pub const fn telnet(&self) -> &Telnet {
        &self.telnet
    }

    /// Own the entire read block until it completes or the connection is
    /// retired. The count and work budget span every automatic reply pause.
    pub fn receive<'session, 'wire>(
        &'session mut self,
        bytes: &'wire [u8],
    ) -> Result<Receive<'session, 'wire>, Fault> {
        self.require_open()?;
        if bytes.len() > MAX_RECEIVE_BYTES {
            self.closed = true;
            return Err(Fault::ReceiveLimit);
        }
        Ok(Receive {
            session: self,
            bytes,
            offset: 0,
            done: false,
            budget: BlockBudget::default(),
            parsed: Vec::with_capacity(3),
            reply_update: None,
        })
    }

    /// Finish a clean transport EOF and apply an incomplete final character
    /// using the decoder's replacement policy before publishing the close.
    pub fn finish(&mut self) -> Progress {
        let mut sink = Vec::new();
        let outcome = self.finish_inner(&mut sink);
        self.closed = true;
        Progress {
            consumed: 0,
            notices: sink,
            state: outcome.map_or_else(State::Failed, |()| State::Complete),
        }
    }

    fn finish_inner(&mut self, sink: &mut Vec<Notice>) -> Result<(), Fault> {
        self.require_open()?;
        let mut budget = BlockBudget::default();
        let mut parsed = Vec::with_capacity(2);
        let result = self.parser.finish(&mut |event| parsed.push(event));
        for event in parsed {
            // EOF can only produce final decoded text.
            let reply = self.apply(event, &mut budget, sink)?;
            debug_assert!(reply.is_none());
        }
        result.map_err(Fault::Codec)?;
        if let Err(warning) = self.telnet.check_eof() {
            budget.publish(sink, Notice::TelnetWarning(warning))?;
        }
        budget.publish(sink, Notice::PeerClosed)
    }

    /// Retire the protocol without applying buffered input following an I/O failure.
    pub fn retire(&mut self) {
        self.closed = true;
    }

    /// Resize both presentation surfaces and save the same size for NAWS.
    pub fn resize(&mut self, size: Size) -> Result<Option<Resized>, Fault> {
        self.require_open()?;
        if !self.terminal.resize(size) {
            return Ok(None);
        }
        let reply = self.telnet.resize(size);
        Ok(Some(Resized {
            notice: self.display_notice(false),
            reply,
        }))
    }

    pub fn prepare_key(&self, key: Key, modifiers: Modifiers) -> Result<Prepared, PrepareError> {
        self.prepare(|| input::key(key, modifiers, self.terminal.modes(), self.backspace))
    }

    pub fn prepare_text(&self, text: &str, alt: bool) -> Result<Prepared, PrepareError> {
        self.prepare(|| input::text(text, self.encoding, alt))
    }

    pub fn prepare_paste(&self, text: &str) -> Result<Prepared, PrepareError> {
        self.prepare(|| input::paste(text, self.encoding, self.terminal.modes()))
    }

    pub fn prepare_mouse(&self, event: MouseEvent) -> Result<Prepared, PrepareError> {
        self.prepare(|| input::mouse(event, self.terminal.modes(), self.telnet.size()))
    }

    /// Frame already validated user data without applying it to the display.
    pub fn application_units<'input>(
        &self,
        input: &'input Prepared,
    ) -> Result<ApplicationUnits<'input>, Fault> {
        self.require_open()?;
        Ok(self.telnet.application_units(input.expose()))
    }

    fn prepare(
        &self,
        operation: impl FnOnce() -> Result<Prepared, InputError>,
    ) -> Result<Prepared, PrepareError> {
        self.require_open().map_err(|_| PrepareError::Closed)?;
        operation().map_err(PrepareError::Input)
    }

    fn require_open(&self) -> Result<(), Fault> {
        if self.closed {
            Err(Fault::Closed)
        } else {
            Ok(())
        }
    }

    fn display_notice(&mut self, reset: bool) -> Notice {
        self.generation = self.generation.saturating_add(1);
        let generation = self.generation;
        if reset {
            Notice::Reset { generation }
        } else {
            Notice::Display { generation }
        }
    }

    fn apply(
        &mut self,
        event: ParserEvent,
        budget: &mut BlockBudget,
        sink: &mut Vec<Notice>,
    ) -> Result<Option<WireBytes>, Fault> {
        if matches!(&event, ParserEvent::Print(text) if text.had_replacement) {
            budget.publish(sink, Notice::TextReplacement)?;
        }
        // The dispatcher checks the slot before applying a visible effect.
        budget
            .work
            .set_effect_available(budget.effects < MAX_RECEIVE_EFFECTS);
        let notice = match self.terminal.apply(event, &mut budget.work) {
            Ok(Effect::None) => return Ok(None),
            Ok(Effect::Changed) => self.display_notice(false),
            Ok(Effect::Reset) => self.display_notice(true),
            Ok(Effect::Bell) => Notice::Bell,
            Ok(Effect::TitleChanged) => Notice::TitleChanged,
            Ok(Effect::Reply(bytes)) => {
                budget.effects += 1;
                return Ok(Some(self.telnet.frame_reply(bytes)));
            }
            Err(ApplyError::EffectLimit) => return Err(Fault::EffectLimit),
            Err(ApplyError::Work(error)) => {
                if error.changed {
                    let notice = self.display_notice(false);
                    budget.publish(sink, notice)?;
                }
                return Err(Fault::WorkLimit);
            }
        };
        budget.publish(sink, notice)?;
        Ok(None)
    }
}

#[derive(Default)]
struct BlockBudget {
    work: Budget,
    effects: usize,
}

impl BlockBudget {
    fn check_effect(&self) -> Result<(), Fault> {
        if self.effects == MAX_RECEIVE_EFFECTS {
            Err(Fault::EffectLimit)
        } else {
            Ok(())
        }
    }

    fn publish(&mut self, sink: &mut Vec<Notice>, notice: Notice) -> Result<(), Fault> {
        self.check_effect()?;
        self.effects += 1;
        sink.push(notice);
        Ok(())
    }
}

pub struct Receive<'session, 'wire> {
    session: &'session mut Session,
    bytes: &'wire [u8],
    offset: usize,
    done: bool,
    budget: BlockBudget,
    parsed: Vec<ParserEvent>,
    reply_update: Option<Pending>,
}

impl Receive<'_, '_> {
    /// Advance until an automatic response needs sending or this block ends.
    /// After a reply, only call again once the entire reply has been written.
    pub fn advance(&mut self) -> Progress {
        let start = self.offset;
        let mut sink = Vec::new();
        let state = match self.advance_inner(&mut sink) {
            Ok(Some(reply)) => State::Reply(reply),
            Ok(None) => {
                self.done = true;
                State::Complete
            }
            Err(fault) => {
                self.done = true;
                self.session.retire();
                State::Failed(fault)
            }
        };
        Progress {
            consumed: self.offset - start,
            notices: sink,
            state,
        }
    }

    fn advance_inner(&mut self, sink: &mut Vec<Notice>) -> Result<Option<WireBytes>, Fault> {
        if self.done {
            return self.session.require_open().map(|()| None);
        }

        if let Some(staged) = self.reply_update.take() {
            // Resuming acknowledges that the complete reply was written.
            self.session.telnet.commit(staged);
        }

        while let Some(&byte) = self.bytes.get(self.offset) {
            self.offset += 1;
            let Some(mut staged) = self.session.telnet.stage(byte) else {
                continue;
            };
            if matches!(
                staged.event,
                Some(TelnetEvent::Send(_) | TelnetEvent::Warning(_))
            ) {
                // Publish preceding text before a protocol effect. A scalar
                // may span Telnet commands without ending its text run.
                self.flush(sink)?;
                self.budget.check_effect()?;
            }
            if matches!(staged.event, Some(TelnetEvent::Send(_)))
                && let Some(TelnetEvent::Send(reply)) = staged.event.take()
            {
                self.budget.effects += 1;
                self.reply_update = Some(staged);
                return Ok(Some(reply));
            }
            let pending = match self.session.telnet.commit(staged) {
                Some(TelnetEvent::Byte(byte)) => {
                    let result = self
                        .session
                        .parser
                        .push(byte, &mut |event| self.parsed.push(event));
                    let reply = self.apply_parsed(sink)?;
                    result.map_err(Fault::Codec)?;
                    reply
                }
                Some(TelnetEvent::Send(_)) => unreachable!("replies pause the read block"),
                Some(TelnetEvent::Warning(warning)) => {
                    self.budget.publish(sink, Notice::TelnetWarning(warning))?;
                    None
                }
                None => None,
            };
            if pending.is_some() {
                return Ok(pending);
            }
        }
        self.flush(sink)?;
        Ok(None)
    }

    fn flush(&mut self, sink: &mut Vec<Notice>) -> Result<(), Fault> {
        let result = self
            .session
            .parser
            .flush_text(&mut |event| self.parsed.push(event));
        let reply = self.apply_parsed(sink)?;
        debug_assert!(reply.is_none(), "a flush emits only text");
        result.map_err(Fault::Codec)
    }

    fn apply_parsed(&mut self, sink: &mut Vec<Notice>) -> Result<Option<WireBytes>, Fault> {
        for event in self.parsed.drain(..) {
            // A parser step can emit preceding text together with a control.
            // A complete query is always the last event for that byte.
            if let Some(reply) = self.session.apply(event, &mut self.budget, sink)? {
                return Ok(Some(reply));
            }
        }
        Ok(None)
    }
}

impl Drop for Receive<'_, '_> {
    fn drop(&mut self) {
        if !self.done {
            self.session.retire();
        }
    }
}

#[cfg(test)]
mod tests;
