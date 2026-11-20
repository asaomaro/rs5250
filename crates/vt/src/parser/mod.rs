//! A byte-oriented VT lexer. A control begins before character decoding, while
//! buffered bytes in the same print run can span any TCP chunk (research F3).

mod parameters;

use std::fmt;

use zeroize::{Zeroize, Zeroizing};

use crate::codec::{CodecError, Decoded, Decoder, Encoding};

use parameters::Header;

const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;
const CAN: u8 = 0x18;
const SUB: u8 = 0x1a;
const ST_8BIT: u8 = 0x9c;
const MAX_HEADER_BYTES: usize = 256;
const MAX_STRING_BYTES: usize = 8 * 1024;
const PRINT_BATCH_BYTES: usize = 1024;

#[derive(Clone, Eq, PartialEq)]
pub enum Parameter {
    Value(Option<u16>),
    Group(Vec<Option<u16>>),
}

impl fmt::Debug for Parameter {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Value(_) => output.write_str("Value"),
            Self::Group(items) => output.debug_tuple("Group").field(&items.len()).finish(),
        }
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct Sequence {
    pub prefix: Option<u8>,
    pub parameters: Vec<Parameter>,
    pub intermediates: Vec<u8>,
    pub final_byte: u8,
}

impl fmt::Debug for Sequence {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_struct("Sequence")
            .field("parameter_count", &self.parameters.len())
            .field("intermediate_count", &self.intermediates.len())
            .finish_non_exhaustive()
    }
}

pub struct ControlPayload(Zeroizing<Vec<u8>>);

impl ControlPayload {
    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

pub enum Event {
    Print(Decoded),
    Execute(u8),
    Escape(Sequence),
    Csi(Sequence),
    Osc {
        command: u16,
        content: Decoded,
    },
    Dcs {
        command: Sequence,
        payload: ControlPayload,
    },
}

impl fmt::Debug for Event {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Print(text) => output.debug_tuple("Print").field(text).finish(),
            Self::Execute(_) => output.write_str("Execute"),
            Self::Escape(sequence) => output.debug_tuple("Escape").field(sequence).finish(),
            Self::Csi(sequence) => output.debug_tuple("Csi").field(sequence).finish(),
            Self::Osc { content, .. } => output.debug_tuple("Osc").field(content).finish(),
            Self::Dcs { command, payload } => output
                .debug_struct("Dcs")
                .field("command", command)
                .field("bytes", &payload.expose().len())
                .finish(),
        }
    }
}

#[derive(Default)]
enum State {
    #[default]
    Ground,
    Escape {
        intermediates: Vec<u8>,
        discard: bool,
    },
    Csi {
        header: Header,
        discard: bool,
    },
    Dcs(Header),
    String(ControlString),
}

enum StringKind {
    Osc,
    Dcs(Sequence),
    Ignore,
}

struct ControlString {
    kind: StringKind,
    data: Zeroizing<Vec<u8>>,
    pending_escape: bool,
    discarded: bool,
}

impl ControlString {
    fn new(kind: StringKind) -> Self {
        Self {
            kind,
            data: Zeroizing::default(),
            pending_escape: false,
            discarded: false,
        }
    }

    fn push(&mut self, byte: u8) {
        if self.discarded || matches!(self.kind, StringKind::Ignore) {
            return;
        }
        if self.data.len() == MAX_STRING_BYTES {
            self.discarded = true;
            self.data = Zeroizing::default();
        } else {
            self.data.push(byte);
        }
    }
}

pub struct Parser {
    encoding: Encoding,
    decoder: Decoder,
    eight_bit_controls: bool,
    state: State,
    text_run: bool,
    print: Zeroizing<Vec<u8>>,
}

impl Parser {
    pub fn new(encoding: Encoding) -> Result<Self, CodecError> {
        if !encoding.can_encode() {
            return Err(CodecError::ReceiveOnly);
        }
        Ok(Self {
            encoding,
            decoder: Decoder::new(encoding),
            eight_bit_controls: false,
            state: State::Ground,
            text_run: false,
            print: Zeroizing::default(),
        })
    }

    /// For a known 8-bit control source, reserve 0x80–0x9f for C1.
    /// Use the default when those bytes can belong to encoded characters.
    pub fn with_eight_bit_controls(mut self, enabled: bool) -> Self {
        self.eight_bit_controls = enabled;
        self
    }

    /// Advance through one byte, delivering all complete events in order.
    pub fn push(&mut self, byte: u8, emit: &mut impl FnMut(Event)) -> Result<(), CodecError> {
        match std::mem::take(&mut self.state) {
            State::String(string) => self.string_byte(string, byte, emit),
            state => self.control_or_print(state, byte, emit),
        }
    }

    /// Publish decoded text already present without ending a split character.
    pub fn flush_text(&mut self, emit: &mut impl FnMut(Event)) -> Result<(), CodecError> {
        if !self.print.is_empty() {
            let text = self.decoder.feed(&self.print)?;
            self.print.as_mut_slice().zeroize();
            self.print.clear();
            emit_text(text, emit);
        }
        Ok(())
    }

    /// Finish the final text run. An incomplete command produces no effect.
    pub fn finish(&mut self, emit: &mut impl FnMut(Event)) -> Result<(), CodecError> {
        self.state = State::Ground;
        self.end_text_run(emit)
    }

    fn end_text_run(&mut self, emit: &mut impl FnMut(Event)) -> Result<(), CodecError> {
        if self.text_run {
            self.flush_text(emit)?;
            emit_text(self.decoder.finish_run()?, emit);
            self.text_run = false;
        }
        Ok(())
    }

    fn control_or_print(
        &mut self,
        state: State,
        byte: u8,
        emit: &mut impl FnMut(Event),
    ) -> Result<(), CodecError> {
        let discarded = matches!(
            state,
            State::Escape { discard: true, .. } | State::Csi { discard: true, .. }
        );
        match byte {
            ESC => {
                self.end_text_run(emit)?;
                self.state = new_escape();
            }
            CAN | SUB => self.end_text_run(emit)?,
            0x00..=0x1f => {
                self.end_text_run(emit)?;
                if !discarded && !matches!(state, State::Dcs(_)) {
                    emit(Event::Execute(byte));
                }
                self.state = state;
            }
            0x7f => {
                self.end_text_run(emit)?;
                self.state = state;
            }
            0x80..=0x9f if self.eight_bit_controls && !discarded => {
                self.end_text_run(emit)?;
                self.c1(byte, emit);
            }
            _ => match state {
                State::Ground => {
                    self.text_run = true;
                    self.print.push(byte);
                    if self.print.len() == PRINT_BATCH_BYTES {
                        self.flush_text(emit)?;
                    }
                }
                State::Escape {
                    intermediates,
                    discard,
                } => self.escape(intermediates, discard, byte, emit),
                State::Csi { header, discard } => self.csi(header, discard, byte, emit),
                State::Dcs(header) => self.dcs(header, byte),
                State::String(_) => unreachable!("control string bytes have their own state"),
            },
        }
        Ok(())
    }

    fn c1(&mut self, byte: u8, emit: &mut impl FnMut(Event)) {
        self.state = match byte {
            0x90 => new_dcs(),
            0x98 | 0x9e | 0x9f => State::String(ControlString::new(StringKind::Ignore)),
            0x9b => new_csi(),
            0x9d => State::String(ControlString::new(StringKind::Osc)),
            ST_8BIT => State::Ground,
            0x84 | 0x85 | 0x88 | 0x8d => {
                emit(Event::Escape(escape_sequence(Vec::new(), byte - 0x40)));
                State::Ground
            }
            _ => {
                emit(Event::Execute(byte));
                State::Ground
            }
        };
    }

    fn escape(
        &mut self,
        mut intermediates: Vec<u8>,
        discard: bool,
        byte: u8,
        emit: &mut impl FnMut(Event),
    ) {
        if (0x30..=0x7e).contains(&byte) {
            if !discard {
                self.state = if intermediates.is_empty() {
                    match byte {
                        b'[' => new_csi(),
                        b'P' => new_dcs(),
                        b']' => State::String(ControlString::new(StringKind::Osc)),
                        b'X' | b'^' | b'_' => State::String(ControlString::new(StringKind::Ignore)),
                        _ => {
                            emit(Event::Escape(escape_sequence(intermediates, byte)));
                            State::Ground
                        }
                    }
                } else {
                    emit(Event::Escape(escape_sequence(intermediates, byte)));
                    State::Ground
                };
            }
        } else if !discard
            && (0x20..=0x2f).contains(&byte)
            && intermediates.len() < MAX_HEADER_BYTES
        {
            intermediates.push(byte);
            self.state = State::Escape {
                intermediates,
                discard: false,
            };
        } else {
            self.state = State::Escape {
                intermediates: Vec::new(),
                discard: true,
            };
        }
    }

    fn csi(&mut self, mut header: Header, discard: bool, byte: u8, emit: &mut impl FnMut(Event)) {
        if (0x40..=0x7e).contains(&byte) {
            if !discard {
                emit(Event::Csi(header.finish(byte)));
            }
        } else if !discard && header.push(byte) {
            self.state = State::Csi {
                header,
                discard: false,
            };
        } else {
            self.state = State::Csi {
                header: Header::default(),
                discard: true,
            };
        }
    }

    fn dcs(&mut self, mut header: Header, byte: u8) {
        if (0x40..=0x7e).contains(&byte) {
            let kind = StringKind::Dcs(header.finish(byte));
            self.state = State::String(ControlString::new(kind));
        } else if header.push(byte) {
            self.state = State::Dcs(header);
        } else {
            self.state = State::String(ControlString::new(StringKind::Ignore));
        }
    }

    fn string_byte(
        &mut self,
        mut string: ControlString,
        byte: u8,
        emit: &mut impl FnMut(Event),
    ) -> Result<(), CodecError> {
        if string.pending_escape {
            if byte == b'\\' {
                return self.end_string(string, emit);
            }
            // An ESC that does not form ST abandons the unfinished string.
            return self.control_or_print(new_escape(), byte, emit);
        }

        match byte {
            CAN | SUB => return Ok(()),
            ESC => string.pending_escape = true,
            BEL if matches!(string.kind, StringKind::Osc) => return self.end_string(string, emit),
            ST_8BIT if self.eight_bit_controls => return self.end_string(string, emit),
            _ => string.push(byte),
        }
        self.state = State::String(string);
        Ok(())
    }

    fn end_string(
        &self,
        string: ControlString,
        emit: &mut impl FnMut(Event),
    ) -> Result<(), CodecError> {
        if string.discarded {
            return Ok(());
        }
        match string.kind {
            StringKind::Ignore => {}
            StringKind::Dcs(command) => emit(Event::Dcs {
                command,
                payload: ControlPayload(string.data),
            }),
            StringKind::Osc => {
                let (command, body) = string
                    .data
                    .iter()
                    .position(|&byte| byte == b';')
                    .map_or((string.data.as_slice(), &[][..]), |separator| {
                        (&string.data[..separator], &string.data[separator + 1..])
                    });
                if !command.is_empty()
                    && command.len() <= 5
                    && let Some(command) = parameters::number(command)
                {
                    let mut decoder = Decoder::new(self.encoding);
                    let content = decoder.complete(body)?;
                    emit(Event::Osc { command, content });
                }
            }
        }
        Ok(())
    }
}

fn emit_text(text: Decoded, emit: &mut impl FnMut(Event)) {
    if !text.expose().is_empty() {
        emit(Event::Print(text));
    }
}

fn new_escape() -> State {
    State::Escape {
        intermediates: Vec::new(),
        discard: false,
    }
}

fn new_csi() -> State {
    State::Csi {
        header: Header::default(),
        discard: false,
    }
}

fn new_dcs() -> State {
    State::Dcs(Header::default())
}

fn escape_sequence(intermediates: Vec<u8>, final_byte: u8) -> Sequence {
    Sequence {
        prefix: None,
        parameters: Vec::new(),
        intermediates,
        final_byte,
    }
}

#[cfg(test)]
mod tests;
