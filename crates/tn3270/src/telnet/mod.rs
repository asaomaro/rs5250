//! Pure Telnet framing and terminal negotiation.
mod framing;

pub use framing::{FramingError, Lexer, Negotiation, Subnegotiation, Token};
