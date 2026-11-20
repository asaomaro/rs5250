//! Directional Telnet options feed the record owner; a mode change cannot reuse pending bytes (D1).
use super::{
    FramingError, Lexer, Negotiation, Subnegotiation, Token, environment,
    extended::Extended,
    framing::{EOR, IAC, SB, SE},
};
use crate::terminal::TerminalOptions;
use std::fmt;
use zeroize::Zeroizing;

const BINARY: u8 = 0;
const TERMINAL_TYPE: u8 = 24;
const RECORD_OPTION: u8 = 25;
const NEW_ENVIRON: u8 = 39;
const TN3270E: u8 = 40;
const MAX_RECORD_BYTES: usize = 64 * 1024;
const EXTENDED_HEADER: usize = 5;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Negotiating,
    Basic3270,
    Extended3270,
    ExtendedNvt,
    Closed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TelnetError {
    Framing(FramingError),
    Allocation,
    RecordLimit,
    SubnegotiationLimit,
    InvalidSubnegotiation,
    UnexpectedNegotiation,
    DeviceRejected(u8),
    NegotiationLost,
    IncompleteNegotiation,
    TruncatedRecord,
    PrematureRecord,
    UnsupportedDataType,
    WrongMode,
    Closed,
}

impl fmt::Display for TelnetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl std::error::Error for TelnetError {}

/// Owned wire bytes with explicit access and a length-only diagnostic representation.
#[derive(Eq, PartialEq)]
pub struct WireBytes {
    data: Zeroizing<Vec<u8>>,
    offset: usize,
}

impl WireBytes {
    pub(crate) fn from_owned(data: Zeroizing<Vec<u8>>) -> Self {
        Self { data, offset: 0 }
    }

    pub(crate) fn retained_bytes(&self) -> usize {
        self.data.capacity()
    }

    pub fn expose(&self) -> &[u8] {
        &self.data[self.offset..]
    }
}
impl fmt::Debug for WireBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WireBytes")
            .field("bytes", &self.expose().len())
            .finish()
    }
}

#[derive(Eq, PartialEq)]
pub enum Event {
    Send(WireBytes),
    Display { bytes: WireBytes, reset: bool },
    Nvt { bytes: WireBytes, reset: bool },
    Greeting(u8),
}

impl fmt::Debug for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send(bytes) => f.debug_tuple("Send").field(bytes).finish(),
            Self::Display { bytes, reset } => f
                .debug_struct("Display")
                .field("bytes", bytes)
                .field("reset", reset)
                .finish(),
            Self::Nvt { bytes, reset } => f
                .debug_struct("Nvt")
                .field("bytes", bytes)
                .field("reset", reset)
                .finish(),
            Self::Greeting(_) => f.write_str("Greeting { redacted }"),
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum OptionState {
    Off,
    On,
    Refused,
}

pub struct Engine {
    options: TerminalOptions,
    lexer: Lexer,
    local: [OptionState; 256],
    peer: [OptionState; 256],
    extended: Extended,
    mode: Mode,
    record: Zeroizing<Vec<u8>>,
    assigned: Option<Zeroizing<String>>,
}

impl Engine {
    pub fn new(options: TerminalOptions) -> Self {
        Self {
            options,
            lexer: Lexer::default(),
            local: [OptionState::Off; 256],
            peer: [OptionState::Off; 256],
            extended: Extended::Idle,
            mode: Mode::Negotiating,
            record: Zeroizing::new(Vec::new()),
            assigned: None,
        }
    }

    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// The host-assigned device name is available after successful enhanced negotiation.
    pub fn expose_assigned_device(&self) -> Option<&str> {
        if self.extended != Extended::Ready {
            return None;
        }
        self.assigned.as_ref().map(|name| name.as_str())
    }

    pub fn push(&mut self, byte: u8) -> Result<Option<Event>, TelnetError> {
        if self.mode == Mode::Closed {
            return Err(TelnetError::Closed);
        }
        let result = self
            .lexer
            .push(byte)
            .map_err(TelnetError::Framing)
            .and_then(|token| {
                if let Some(token) = token {
                    self.accept(token)
                } else {
                    Ok(None)
                }
            });
        if result.is_err() {
            self.mode = Mode::Closed;
            self.extended = Extended::Idle;
            self.assigned = None;
            self.record = Zeroizing::default();
            self.lexer = Lexer::default();
        }
        result
    }

    pub fn finish(self) -> Result<(), TelnetError> {
        if self.mode == Mode::Closed {
            return Err(TelnetError::Closed);
        }
        self.lexer.finish().map_err(TelnetError::Framing)?;
        if self.mode == Mode::Negotiating {
            return Err(TelnetError::IncompleteNegotiation);
        }
        if self.record.is_empty() {
            Ok(())
        } else {
            Err(TelnetError::TruncatedRecord)
        }
    }

    pub fn encode_display(&self, payload: &[u8]) -> Result<WireBytes, TelnetError> {
        match self.mode {
            Mode::Basic3270 => record(&[], payload),
            Mode::Extended3270 => record(&[0; EXTENDED_HEADER], payload),
            _ => Err(TelnetError::WrongMode),
        }
    }

    pub fn encode_nvt(&self, payload: &[u8]) -> Result<WireBytes, TelnetError> {
        if self.mode != Mode::ExtendedNvt {
            return Err(TelnetError::WrongMode);
        }
        record(&[5, 0, 0, 0, 0], payload)
    }

    fn accept(&mut self, token: Token) -> Result<Option<Event>, TelnetError> {
        match token {
            Token::Data(byte) if self.mode == Mode::Negotiating => {
                if self.extended != Extended::Idle {
                    return Err(TelnetError::PrematureRecord);
                }
                Ok(Some(Event::Greeting(byte)))
            }
            Token::Data(byte) => {
                if self.record.len() == MAX_RECORD_BYTES {
                    return Err(TelnetError::RecordLimit);
                }
                if self.record.capacity() == 0 {
                    self.record
                        .try_reserve_exact(MAX_RECORD_BYTES)
                        .map_err(|_| TelnetError::Allocation)?;
                }
                self.record.push(byte);
                Ok(None)
            }
            Token::EndOfRecord => self.complete_record(),
            Token::Negotiate(verb, option) => self.negotiate(verb, option),
            Token::Subnegotiation(option) => self.subnegotiation(&option),
            Token::Command(_) => Ok(None),
        }
    }

    fn complete_record(&mut self) -> Result<Option<Event>, TelnetError> {
        let data = std::mem::take(&mut self.record);
        let event = match self.mode {
            Mode::Negotiating => return Err(TelnetError::PrematureRecord),
            Mode::Closed => return Err(TelnetError::Closed),
            Mode::Basic3270 if data.is_empty() => return Ok(None),
            Mode::Basic3270 => Event::Display {
                bytes: WireBytes { data, offset: 0 },
                reset: false,
            },
            Mode::Extended3270 | Mode::ExtendedNvt => {
                let old_mode = self.mode;
                let [data_type, _, _, _, _, ..] = data.as_slice() else {
                    return Err(TelnetError::TruncatedRecord);
                };
                match *data_type {
                    0 => {
                        self.mode = Mode::Extended3270;
                        Event::Display {
                            bytes: WireBytes {
                                data,
                                offset: EXTENDED_HEADER,
                            },
                            reset: self.mode != old_mode,
                        }
                    }
                    5 => {
                        self.mode = Mode::ExtendedNvt;
                        Event::Nvt {
                            bytes: WireBytes {
                                data,
                                offset: EXTENDED_HEADER,
                            },
                            reset: self.mode != old_mode,
                        }
                    }
                    _ => return Err(TelnetError::UnsupportedDataType),
                }
            }
        };
        Ok(Some(event))
    }

    fn negotiate(&mut self, verb: Negotiation, option: u8) -> Result<Option<Event>, TelnetError> {
        use Negotiation::{Do, Dont, Will, Wont};
        let local = matches!(verb, Do | Dont);
        let supported = match (local, option) {
            (_, BINARY | RECORD_OPTION) | (true, TERMINAL_TYPE | NEW_ENVIRON) => true,
            (true, TN3270E) => self.options.permits_tn3270e(),
            _ => false,
        };
        let side = if local {
            &mut self.local
        } else {
            &mut self.peer
        };
        let state = &mut side[usize::from(option)];
        let positive = if local { Will } else { Do };
        let negative = if local { Wont } else { Dont };
        let enable = matches!(verb, Will | Do);
        let (next, answer) = match (enable, supported, *state) {
            (true, true, OptionState::On) | (true, false, OptionState::Refused) => return Ok(None),
            (true, true, _) => (OptionState::On, Some(positive)),
            (true, false, _) => (OptionState::Refused, Some(negative)),
            (false, _, OptionState::On) => (OptionState::Off, Some(negative)),
            (false, _, _) => (OptionState::Off, None),
        };
        *state = next;
        if local && option == TN3270E && answer.is_some() {
            if next == OptionState::On {
                if !self.record.is_empty() {
                    return Err(TelnetError::UnexpectedNegotiation);
                }
                self.extended = Extended::DeviceOffer;
                self.mode = Mode::Negotiating;
            } else if self.extended != Extended::Idle {
                return Err(TelnetError::NegotiationLost);
            }
        }
        if self.extended == Extended::Idle {
            let ready = [BINARY, RECORD_OPTION].iter().all(|&code| {
                let code = usize::from(code);
                self.local[code] == OptionState::On && self.peer[code] == OptionState::On
            });
            if ready {
                self.mode = Mode::Basic3270;
            } else if self.mode == Mode::Basic3270 {
                return Err(TelnetError::NegotiationLost);
            }
        }
        Ok(answer.map(|answer| {
            Event::Send(WireBytes::from_owned(Zeroizing::new(vec![
                IAC,
                answer as u8,
                option,
            ])))
        }))
    }

    fn subnegotiation(&mut self, option: &Subnegotiation) -> Result<Option<Event>, TelnetError> {
        let code = option.option();
        if !matches!(code, TERMINAL_TYPE | NEW_ENVIRON | TN3270E) {
            return Ok(None);
        }
        if self.local[usize::from(code)] != OptionState::On {
            return Err(TelnetError::UnexpectedNegotiation);
        }
        let body = option.expose_body();
        let payload = match code {
            TERMINAL_TYPE => {
                if body != [1] {
                    return Err(TelnetError::InvalidSubnegotiation);
                }
                let terminal = self.options.terminal_type(false);
                let name = self.options.resource_name();
                let length = 1 + terminal.len() + name.map_or(0, |name| 1 + name.len());
                let mut payload = Zeroizing::new(Vec::new());
                payload
                    .try_reserve_exact(length)
                    .map_err(|_| TelnetError::Allocation)?;
                payload.push(0);
                payload.extend_from_slice(terminal.as_bytes());
                if let Some(name) = name {
                    payload.push(b'@');
                    payload.extend_from_slice(name.as_bytes());
                }
                Some(payload)
            }
            NEW_ENVIRON => Some(environment::response(body, &self.options)?),
            TN3270E => {
                let response = self
                    .extended
                    .receive(body, &self.options, &mut self.assigned)?;
                if self.extended == Extended::Ready {
                    self.mode = Mode::Extended3270;
                }
                response
            }
            _ => unreachable!("checked subnegotiation option"),
        };
        payload
            .map(|body| escaped_frame(&[IAC, SB, code], &body, [IAC, SE]).map(Event::Send))
            .transpose()
    }
}

fn record(header: &[u8], payload: &[u8]) -> Result<WireBytes, TelnetError> {
    if payload.len() > MAX_RECORD_BYTES - header.len() {
        return Err(TelnetError::RecordLimit);
    }
    // The fixed extended header only contains data type and zeroes, so it has no IAC to escape.
    escaped_frame(header, payload, [IAC, EOR])
}

fn escaped_frame(prefix: &[u8], body: &[u8], suffix: [u8; 2]) -> Result<WireBytes, TelnetError> {
    let length =
        prefix.len() + body.len() + body.iter().filter(|&&byte| byte == IAC).count() + suffix.len();
    let mut data = Zeroizing::new(Vec::new());
    data.try_reserve_exact(length)
        .map_err(|_| TelnetError::Allocation)?;
    data.extend_from_slice(prefix);
    for &byte in body {
        data.push(byte);
        if byte == IAC {
            data.push(IAC);
        }
    }
    data.extend_from_slice(&suffix);
    Ok(WireBytes::from_owned(data))
}

#[cfg(test)]
mod tests;
