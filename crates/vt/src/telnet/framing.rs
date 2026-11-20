use zeroize::Zeroizing;

use super::{IAC, Warning};

const SE: u8 = 240;
const SB: u8 = 250;
pub(super) const WILL: u8 = 251;
pub(super) const WONT: u8 = 252;
pub(super) const DO: u8 = 253;
pub(super) const DONT: u8 = 254;

const MAX_SUB_BYTES: usize = 4096;

#[derive(Clone, Copy, Default)]
enum State {
    #[default]
    Data,
    Command,
    Option(u8),
    SubOption,
    SubData,
    SubCommand,
}

pub(super) enum Token {
    Data(u8),
    Option { verb: u8, code: u8 },
    Sub { code: u8, bytes: Zeroizing<Vec<u8>> },
    Warning(Warning),
}

#[derive(Default)]
pub(super) struct Framer {
    state: State,
    code: Option<u8>,
    body: Zeroizing<Vec<u8>>,
    discard: Option<Warning>,
}

impl Framer {
    pub(super) fn push(&mut self, byte: u8) -> Option<Token> {
        match std::mem::take(&mut self.state) {
            State::Data if byte != IAC => return Some(Token::Data(byte)),
            State::Data => self.state = State::Command,
            State::Command => match byte {
                IAC => return Some(Token::Data(IAC)),
                WILL | WONT | DO | DONT => self.state = State::Option(byte),
                SB => self.state = State::SubOption,
                _ => {}
            },
            State::Option(verb) => return Some(Token::Option { verb, code: byte }),
            State::SubOption if byte == IAC => {
                self.reject(Warning::MalformedSubnegotiation);
                self.state = State::SubCommand;
            }
            State::SubOption => {
                self.code = Some(byte);
                self.state = State::SubData;
            }
            State::SubData if byte == IAC => self.state = State::SubCommand,
            State::SubData => self.append(byte),
            State::SubCommand => match byte {
                SE => {
                    let code = self.code.take();
                    let bytes = std::mem::take(&mut self.body);
                    return match (self.discard.take(), code) {
                        (None, Some(code)) => Some(Token::Sub { code, bytes }),
                        (reason, _) => Some(Token::Warning(
                            reason.unwrap_or(Warning::MalformedSubnegotiation),
                        )),
                    };
                }
                IAC => self.append(IAC),
                _ => {
                    self.reject(Warning::MalformedSubnegotiation);
                    self.state = State::SubData;
                }
            },
        }
        None
    }

    pub(super) fn complete(&self) -> bool {
        matches!(self.state, State::Data)
    }

    fn append(&mut self, byte: u8) {
        self.state = State::SubData;
        if self.discard.is_some() {
            return;
        }
        if self.body.len() == MAX_SUB_BYTES {
            self.reject(Warning::SubnegotiationLimit);
            return;
        }
        self.body.push(byte);
    }

    fn reject(&mut self, reason: Warning) {
        if self.discard.is_none() {
            self.discard = Some(reason);
            // Retire the allocation once. Later malformed bytes only have
            // to be skipped until the peer ends the subnegotiation.
            self.body = Zeroizing::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_payload_releases_its_buffer_before_the_end_marker() {
        let mut frame = Framer::default();
        for byte in [IAC, SB, 39]
            .into_iter()
            .chain(std::iter::repeat_n(1, MAX_SUB_BYTES + 1))
        {
            assert!(frame.push(byte).is_none());
        }
        assert_eq!(frame.body.capacity(), 0);
        for _ in 0..128 {
            assert!(frame.push(IAC).is_none());
            assert!(frame.push(DO).is_none());
            assert_eq!(frame.body.capacity(), 0);
        }
        assert!(frame.push(IAC).is_none());
        assert!(matches!(
            frame.push(SE),
            Some(Token::Warning(Warning::SubnegotiationLimit))
        ));
    }
}
