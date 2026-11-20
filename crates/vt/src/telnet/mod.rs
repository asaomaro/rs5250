//! Directional Telnet negotiation for the VT byte stream (research F1–F2).
//! Rendering never participates in option handling or IAC escaping.

mod framing;
mod options;

use std::fmt;

use ts5250_base::telnet_environment::EnvironmentError;
use zeroize::{Zeroize, Zeroizing};

use crate::geometry::Size;

pub use options::{InvalidOptions, Options};

use framing::{DO, DONT, Framer, Token, WILL, WONT};

const IAC: u8 = 255;
const BINARY: u8 = 0;
const ECHO: u8 = 1;
const SGA: u8 = 3;
const TERMINAL_TYPE: u8 = 24;
const NAWS: u8 = 31;
const TERMINAL_SPEED: u8 = 32;
const NEW_ENVIRON: u8 = 39;
const SEND: u8 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Warning {
    SubnegotiationLimit,
    MalformedSubnegotiation,
    IncompleteCommand,
    Allocation,
}

/// Outbound data is visible only through explicit borrowing for I/O.
pub struct WireBytes(Zeroizing<Vec<u8>>);

impl WireBytes {
    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for WireBytes {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output
            .debug_tuple("WireBytes")
            .field(&self.0.len())
            .finish()
    }
}

pub enum Event {
    Byte(u8),
    Send(WireBytes),
    Warning(Warning),
}

impl fmt::Debug for Event {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Byte(_) => output.write_str("Byte"),
            Self::Send(bytes) => output.debug_tuple("Send").field(bytes).finish(),
            Self::Warning(reason) => output.debug_tuple("Warning").field(reason).finish(),
        }
    }
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Agreement {
    #[default]
    Disabled,
    Enabled,
    Refused,
}

/// A complete token whose protocol state has yet to be committed. This
/// keeps negotiations invisible when their response cannot be published.
pub(crate) struct Pending {
    pub(crate) event: Option<Event>,
    update: Update,
}

#[derive(Default)]
enum Update {
    #[default]
    None,
    DataCr(bool),
    Agreement {
        local: bool,
        code: u8,
        next: Agreement,
    },
    TypeSent(usize),
}

impl From<Event> for Pending {
    fn from(event: Event) -> Self {
        Self {
            event: Some(event),
            update: Update::None,
        }
    }
}

pub struct Telnet {
    options: Options,
    frame: Framer,
    local: [Agreement; 256],
    remote: [Agreement; 256],
    size: Size,
    type_cursor: usize,
    last_type: Option<usize>,
    repeated_end: bool,
    after_cr: bool,
}

impl Telnet {
    pub fn new(options: Options, size: Size) -> Self {
        Self {
            options,
            frame: Framer::default(),
            local: [Agreement::Disabled; 256],
            remote: [Agreement::Disabled; 256],
            size,
            type_cursor: 0,
            last_type: None,
            repeated_end: false,
            after_cr: false,
        }
    }

    /// Application bytes and requests remain in wire order across calls.
    pub fn push(&mut self, byte: u8) -> Option<Event> {
        let pending = self.stage(byte)?;
        self.commit(pending)
    }

    pub(crate) fn stage(&mut self, byte: u8) -> Option<Pending> {
        match self.frame.push(byte)? {
            Token::Option { verb, code } => self.negotiate(verb, code),
            Token::Sub { code, bytes } => self.subnegotiate(code, &bytes),
            Token::Warning(reason) => Some(Event::Warning(reason).into()),
            Token::Data(byte) => {
                let binary = self.inbound_binary();
                Some(Pending {
                    event: (binary || !self.after_cr || byte != 0).then_some(Event::Byte(byte)),
                    update: Update::DataCr(!binary && byte == b'\r'),
                })
            }
        }
    }

    pub(crate) fn commit(&mut self, pending: Pending) -> Option<Event> {
        self.apply_update(pending.update);
        pending.event
    }

    fn apply_update(&mut self, update: Update) {
        match update {
            Update::None => {}
            Update::DataCr(pending) => self.after_cr = pending,
            Update::Agreement { local, code, next } => {
                if local {
                    self.local[usize::from(code)] = next;
                    if code == TERMINAL_TYPE && next == Agreement::Disabled {
                        self.type_cursor = 0;
                        self.last_type = None;
                        self.repeated_end = false;
                    }
                } else {
                    self.remote[usize::from(code)] = next;
                    if code == BINARY {
                        self.after_cr = false;
                    }
                }
            }
            Update::TypeSent(index) => {
                self.last_type = Some(index);
                // RFC 1091 uses the repeated last name as an end marker.
                // A further SEND restarts the list.
                if index + 1 < self.options.types.len() {
                    self.type_cursor += 1;
                } else if self.repeated_end {
                    self.repeated_end = false;
                    self.type_cursor = 0;
                } else {
                    self.repeated_end = true;
                }
            }
        }
    }

    pub fn finish(self) -> Result<(), Warning> {
        self.check_eof()
    }

    pub(crate) fn check_eof(&self) -> Result<(), Warning> {
        if self.frame.complete() {
            Ok(())
        } else {
            Err(Warning::IncompleteCommand)
        }
    }

    pub fn terminal_type(&self) -> Option<&str> {
        self.last_type
            .map(|index| self.options.types[index].as_str())
    }

    pub fn host_echoes(&self) -> bool {
        self.remote[usize::from(ECHO)] == Agreement::Enabled
    }

    pub fn host_suppresses_go_ahead(&self) -> bool {
        self.remote[usize::from(SGA)] == Agreement::Enabled
    }

    pub fn outbound_binary(&self) -> bool {
        self.local[usize::from(BINARY)] == Agreement::Enabled
    }

    pub fn inbound_binary(&self) -> bool {
        self.remote[usize::from(BINARY)] == Agreement::Enabled
    }

    pub fn window_size_negotiated(&self) -> bool {
        self.local[usize::from(NAWS)] == Agreement::Enabled
    }

    pub const fn size(&self) -> Size {
        self.size
    }

    /// Remember dimensions even in the absence of a NAWS agreement.
    pub fn resize(&mut self, size: Size) -> Option<WireBytes> {
        let changed = self.size != size;
        self.size = size;
        (changed && self.window_size_negotiated()).then(|| self.naws(Vec::new()))
    }

    /// Feed application bytes in groups that must stay adjacent during pacing.
    /// A group is one input byte, one CR LF pair or one escaped IAC.
    pub fn application_units<'a>(&self, bytes: &'a [u8]) -> ApplicationUnits<'a> {
        ApplicationUnits {
            bytes,
            nvt: !self.outbound_binary(),
            pad_cr: !self.options.is_ibm_i(),
        }
    }

    pub(crate) fn frame_reply(&self, mut bytes: Vec<u8>) -> WireBytes {
        let mut escaped = Zeroizing::new(Vec::with_capacity(bytes.len() * 2));
        for unit in self.application_units(&bytes) {
            escaped.extend_from_slice(unit.expose());
        }
        bytes.zeroize();
        WireBytes(escaped)
    }

    fn negotiate(&self, verb: u8, code: u8) -> Option<Pending> {
        let local = matches!(verb, DO | DONT);
        let allowed = match (local, code) {
            (_, BINARY) => self.options.binary,
            (true, TERMINAL_TYPE | NAWS | TERMINAL_SPEED | NEW_ENVIRON) => true,
            (false, ECHO | SGA) => true,
            _ => false,
        };
        let states = if local { &self.local } else { &self.remote };
        let positive = matches!(verb, DO | WILL);
        let previous = states[usize::from(code)];
        let next = match (positive, allowed) {
            (true, true) => Agreement::Enabled,
            (true, false) => Agreement::Refused,
            (false, _) => Agreement::Disabled,
        };
        if previous == next {
            return None;
        }
        let update = Update::Agreement { local, code, next };
        if !positive && previous != Agreement::Enabled {
            return Some(Pending {
                event: None,
                update,
            });
        }
        let response = match (local, next == Agreement::Enabled) {
            (true, true) => WILL,
            (true, false) => WONT,
            (false, true) => DO,
            (false, false) => DONT,
        };
        let prefix = vec![IAC, response, code];
        let bytes = if local && code == NAWS && next == Agreement::Enabled {
            self.naws(prefix)
        } else {
            WireBytes(Zeroizing::new(prefix))
        };
        Some(Pending {
            event: Some(Event::Send(bytes)),
            update,
        })
    }

    fn subnegotiate(&self, code: u8, bytes: &[u8]) -> Option<Pending> {
        if self.local[usize::from(code)] != Agreement::Enabled {
            return None;
        }
        let data = match (code, bytes) {
            (TERMINAL_TYPE, [SEND]) => return Some(self.send_type()),
            (TERMINAL_SPEED, [SEND]) => subnegotiation(Vec::new(), code, b"\x0038400,38400"),
            (NEW_ENVIRON, [SEND, ..]) => {
                match options::environment_reply(self.options.ibm_i.as_ref(), bytes) {
                    Ok(body) => subnegotiation(Vec::new(), code, &body),
                    Err(error) => {
                        return Some(
                            Event::Warning(match error {
                                EnvironmentError::Malformed => Warning::MalformedSubnegotiation,
                                EnvironmentError::Limit => Warning::SubnegotiationLimit,
                                EnvironmentError::Allocation => Warning::Allocation,
                            })
                            .into(),
                        );
                    }
                }
            }
            _ => return None,
        };
        Some(Event::Send(data).into())
    }

    fn send_type(&self) -> Pending {
        let index = self.type_cursor;
        let name = self.options.types[index].as_bytes();
        let mut body = Vec::with_capacity(name.len() + 1);
        body.push(0); // IS
        body.extend(name);
        Pending {
            event: Some(Event::Send(subnegotiation(
                Vec::new(),
                TERMINAL_TYPE,
                &body,
            ))),
            update: Update::TypeSent(index),
        }
    }

    fn naws(&self, prefix: Vec<u8>) -> WireBytes {
        let [column_high, column_low] = self.size.columns().to_be_bytes();
        let [row_high, row_low] = self.size.rows().to_be_bytes();
        subnegotiation(prefix, NAWS, &[column_high, column_low, row_high, row_low])
    }
}

fn subnegotiation(mut bytes: Vec<u8>, code: u8, body: &[u8]) -> WireBytes {
    bytes.extend([IAC, 250, code]);
    for &byte in body {
        bytes.push(byte);
        if byte == IAC {
            bytes.push(IAC);
        }
    }
    bytes.extend([IAC, 240]);
    WireBytes(Zeroizing::new(bytes))
}

#[derive(Clone)]
pub struct ApplicationUnits<'a> {
    bytes: &'a [u8],
    nvt: bool,
    pad_cr: bool,
}

pub struct ApplicationUnit {
    bytes: [u8; 2],
    len: usize,
}

impl ApplicationUnit {
    pub fn expose(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

impl Drop for ApplicationUnit {
    fn drop(&mut self) {
        self.bytes.zeroize();
    }
}

impl Iterator for ApplicationUnits<'_> {
    type Item = ApplicationUnit;

    fn next(&mut self) -> Option<Self::Item> {
        let (&first, mut rest) = self.bytes.split_first()?;
        let (second, len) = match (first, self.nvt) {
            (IAC, _) => (IAC, 2),
            (b'\r', _) if rest.starts_with(b"\n") => {
                rest = &rest[1..];
                (b'\n', 2)
            }
            (b'\r', true) if self.pad_cr => (0, 2),
            _ => (0, 1),
        };
        self.bytes = rest;
        Some(ApplicationUnit {
            bytes: [first, second],
            len,
        })
    }
}

#[cfg(test)]
mod tests;
