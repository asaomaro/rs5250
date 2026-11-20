//! Telnet tokens are independent of the negotiated terminal mode (F1–F2).

use std::fmt;
use zeroize::Zeroizing;

pub(super) const IAC: u8 = 255;
pub(super) const SB: u8 = 250;
pub(super) const SE: u8 = 240;
pub(super) const EOR: u8 = 239;
pub(super) const MAX_SUBNEGOTIATION_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Negotiation {
    Will = 251,
    Wont = 252,
    Do = 253,
    Dont = 254,
}

#[derive(Eq, PartialEq)]
pub struct Subnegotiation {
    option: u8,
    body: Zeroizing<Vec<u8>>,
}

impl Subnegotiation {
    pub const fn option(&self) -> u8 {
        self.option
    }

    /// Borrow wire data for the option handler.
    pub fn expose_body(&self) -> &[u8] {
        &self.body
    }
}

impl fmt::Debug for Subnegotiation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Subnegotiation")
            .field("option", &self.option)
            .field("body_bytes", &self.body.len())
            .finish()
    }
}

#[derive(Eq, PartialEq)]
pub enum Token {
    Data(u8),
    Command(u8),
    EndOfRecord,
    Negotiate(Negotiation, u8),
    Subnegotiation(Subnegotiation),
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Data(_) => f.write_str("Data { redacted }"),
            Self::Command(code) => f.debug_tuple("Command").field(code).finish(),
            Self::EndOfRecord => f.write_str("EndOfRecord"),
            Self::Negotiate(verb, option) => f
                .debug_tuple("Negotiate")
                .field(verb)
                .field(option)
                .finish(),
            Self::Subnegotiation(body) => body.fmt(f),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FramingError {
    InvalidSubnegotiation,
    SubnegotiationLimit,
    Allocation,
    Truncated,
    Failed,
}

impl fmt::Display for FramingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for FramingError {}

#[derive(Clone, Copy, Default)]
enum State {
    #[default]
    Data,
    Iac,
    Option(Negotiation),
    SubOption,
    SubBody(u8),
    SubIac(u8),
    Failed,
}

/// Incremental lexer. Negotiation and the accumulation of display records belong to its caller.
#[derive(Default)]
pub struct Lexer {
    state: State,
    body: Zeroizing<Vec<u8>>,
}

impl Lexer {
    /// Feed one transport byte. A framing failure retires this lexer.
    pub fn push(&mut self, byte: u8) -> Result<Option<Token>, FramingError> {
        let prior = std::mem::replace(&mut self.state, State::Failed);
        let (state, token) = match prior {
            State::Data if byte == IAC => (State::Iac, None),
            State::Data => (State::Data, Some(Token::Data(byte))),
            State::Iac => match byte {
                IAC => (State::Data, Some(Token::Data(IAC))),
                EOR => (State::Data, Some(Token::EndOfRecord)),
                SB => (State::SubOption, None),
                251 => (State::Option(Negotiation::Will), None),
                252 => (State::Option(Negotiation::Wont), None),
                253 => (State::Option(Negotiation::Do), None),
                254 => (State::Option(Negotiation::Dont), None),
                command => (State::Data, Some(Token::Command(command))),
            },
            State::Option(verb) => (State::Data, Some(Token::Negotiate(verb, byte))),
            State::SubOption => (State::SubBody(byte), None),
            State::SubBody(option) if byte == IAC => (State::SubIac(option), None),
            State::SubIac(option) if byte == IAC => {
                self.append(byte)?;
                (State::SubBody(option), None)
            }
            State::SubIac(option) if byte == SE => {
                let body = std::mem::take(&mut self.body);
                (
                    State::Data,
                    Some(Token::Subnegotiation(Subnegotiation { option, body })),
                )
            }
            State::SubIac(_) => {
                self.body = Zeroizing::default();
                return Err(FramingError::InvalidSubnegotiation);
            }
            State::Failed => return Err(FramingError::Failed),
            State::SubBody(option) => {
                self.append(byte)?;
                (State::SubBody(option), None)
            }
        };
        self.state = state;
        Ok(token)
    }

    /// Check that end-of-stream did not interrupt a Telnet token.
    pub fn finish(self) -> Result<(), FramingError> {
        match self.state {
            State::Data => Ok(()),
            State::Failed => Err(FramingError::Failed),
            _ => Err(FramingError::Truncated),
        }
    }

    fn append(&mut self, byte: u8) -> Result<(), FramingError> {
        if self.body.len() == MAX_SUBNEGOTIATION_BYTES {
            self.body = Zeroizing::default();
            return Err(FramingError::SubnegotiationLimit);
        }
        if self.body.capacity() == 0 {
            // Reserve once so expanding a subnegotiation cannot abandon an un-erased allocation.
            self.body
                .try_reserve_exact(MAX_SUBNEGOTIATION_BYTES)
                .map_err(|_| FramingError::Allocation)?;
        }
        self.body.push(byte);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_options_and_record_end_survive_every_transport_split() {
        let input = [
            0x7f, IAC, IAC, IAC, 243, IAC, 253, 25, IAC, SB, 39, 1, IAC, IAC, 3, IAC, SE, IAC, EOR,
        ];
        for split in 0..=input.len() {
            let mut lexer = Lexer::default();
            let mut tokens = Vec::new();
            for chunk in [&input[..split], &input[split..]] {
                for &byte in chunk {
                    tokens.extend(lexer.push(byte).unwrap());
                }
            }
            assert_eq!(tokens.len(), 6);
            assert_eq!(tokens[0], Token::Data(0x7f));
            assert_eq!(tokens[1], Token::Data(IAC));
            assert_eq!(tokens[2], Token::Command(243));
            assert_eq!(tokens[3], Token::Negotiate(Negotiation::Do, 25));
            let Token::Subnegotiation(option) = &tokens[4] else {
                panic!("missing option")
            };
            assert_eq!(option.option(), 39);
            assert_eq!(option.expose_body(), [1, IAC, 3]);
            assert_eq!(tokens[5], Token::EndOfRecord);
            assert_eq!(lexer.finish(), Ok(()));
        }
    }

    #[test]
    fn terminal_failures_and_incomplete_tokens_never_publish_subnegotiation_data() {
        for input in [
            &[IAC][..],
            &[IAC, 252][..],
            &[IAC, SB][..],
            &[IAC, SB, 39, 1, IAC][..],
        ] {
            let mut lexer = Lexer::default();
            for &byte in input {
                assert_eq!(lexer.push(byte), Ok(None));
            }
            assert_eq!(lexer.finish(), Err(FramingError::Truncated));
        }
        let mut lexer = Lexer::default();
        for byte in [IAC, SB, 39, 0xa5, IAC] {
            assert_eq!(lexer.push(byte), Ok(None));
        }
        assert_eq!(lexer.push(EOR), Err(FramingError::InvalidSubnegotiation));
        assert_eq!(lexer.push(SE), Err(FramingError::Failed));
        assert_eq!(lexer.finish(), Err(FramingError::Failed));
    }

    #[test]
    fn subnegotiation_limit_counts_unescaped_bytes() {
        for overflow in [false, true] {
            let mut lexer = Lexer::default();
            for byte in [IAC, SB, 39] {
                assert_eq!(lexer.push(byte), Ok(None));
            }
            for _ in 0..MAX_SUBNEGOTIATION_BYTES {
                assert_eq!(lexer.push(IAC), Ok(None));
                assert_eq!(lexer.push(IAC), Ok(None));
            }
            assert_eq!(lexer.push(IAC), Ok(None));
            if overflow {
                assert_eq!(lexer.push(IAC), Err(FramingError::SubnegotiationLimit));
            } else {
                let Token::Subnegotiation(option) = lexer.push(SE).unwrap().unwrap() else {
                    panic!("missing subnegotiation")
                };
                assert_eq!(option.expose_body().len(), MAX_SUBNEGOTIATION_BYTES);
                assert!(option.expose_body().iter().all(|&byte| byte == IAC));
            }
        }
    }

    #[test]
    fn debug_renders_structure_only() {
        assert_eq!(format!("{:?}", Token::Data(0xa5)), "Data { redacted }");
        let option = Subnegotiation {
            option: 39,
            body: Zeroizing::new(b"PRIVATE".to_vec()),
        };
        assert_eq!(
            format!("{:?}", Token::Subnegotiation(option)),
            "Subnegotiation { option: 39, body_bytes: 7 }"
        );
    }
}
