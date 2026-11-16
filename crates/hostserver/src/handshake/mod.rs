//! Password-based handshake requests; service data and I/O remain separate owners.
//! Supported identifiers follow the handshake design and research F10/F11 in 20261116-native-hostserver-auth-core.
mod diagnostic;
mod reply;
mod request;

pub use diagnostic::{Diagnostic, Diagnostics};
pub use reply::{
    AttributesReply, EncodedText, RawDate, ReplyStatus, SeedExchangeReply, SignonReply,
    StartServiceReply, UnknownParameters, decode_attributes, decode_seed_exchange, decode_signon,
    decode_start_service,
};

use crate::error::{Error, ErrorKind};
pub use request::{
    encode_close, encode_seed_exchange, encode_signon, encode_signon_attributes,
    encode_start_service,
};

/// Only general services with an implemented seed/start request contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Central,
    File,
    Print,
    Database,
    DataQueue,
    Command,
}
impl Service {
    /// Return the admitted server identifier without inferring support for adjacent values.
    pub const fn server_id(self) -> u16 {
        match self {
            Self::Central => 0xe000,
            Self::File => 0xe002,
            Self::Print => 0xe003,
            Self::Database => 0xe004,
            Self::DataQueue => 0xe007,
            Self::Command => 0xe008,
        }
    }
}
impl TryFrom<u16> for Service {
    type Error = Error;
    fn try_from(value: u16) -> Result<Self, Error> {
        match value {
            0xe000 => Ok(Self::Central),
            0xe002 => Ok(Self::File),
            0xe003 => Ok(Self::Print),
            0xe004 => Ok(Self::Database),
            0xe007 => Ok(Self::DataQueue),
            0xe008 => Ok(Self::Command),
            _ => Err(Error::new(ErrorKind::UnsupportedService)),
        }
    }
}

/// A distinct set prevents using an unknown close request as a successful no-op.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseService {
    Central,
    Database,
    Command,
    Signon,
}
impl CloseService {
    /// Return the server whose explicit close codec is implemented.
    pub const fn server_id(self) -> u16 {
        match self {
            Self::Central => 0xe000,
            Self::Database => 0xe004,
            Self::Command => 0xe008,
            Self::Signon => 0xe009,
        }
    }
}
impl TryFrom<u16> for CloseService {
    type Error = Error;
    fn try_from(value: u16) -> Result<Self, Error> {
        match value {
            0xe000 => Ok(Self::Central),
            0xe004 => Ok(Self::Database),
            0xe008 => Ok(Self::Command),
            0xe009 => Ok(Self::Signon),
            _ => Err(Error::new(ErrorKind::UnsupportedService)),
        }
    }
}
