//! Pure service discovery bytes, separate from the 20-byte host-server framing.
//! Facts: ACS bundled jt400 AS400PortMapDS / AS400PortMapReplyDS / PortMapper;
//! 20261116-native-hostserver-client research F3/F7. Port admission is narrower than the source's signed result.
use std::{error::Error as StdError, fmt, num::NonZeroU16};

use crate::handshake::Service;

/// The discovery endpoint; this is not a fallback port for any requested service.
pub const MAPPER_PORT: u16 = 449;

/// Only services with an implemented password-handshake owner can be discovered here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Signon,
    General(Service),
}

/// The requested endpoint's security selects the service name; it does not enable a TLS transport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    Plaintext,
    Tls,
}

impl Target {
    /// Borrow the complete ASCII request, without a terminator, length prefix, or allocation.
    pub const fn request_bytes(self, security: Security) -> &'static [u8] {
        match (self, security) {
            (Self::Signon, Security::Plaintext) => b"as-signon",
            (Self::Signon, Security::Tls) => b"as-signon-s",
            (Self::General(Service::Central), Security::Plaintext) => b"as-central",
            (Self::General(Service::Central), Security::Tls) => b"as-central-s",
            (Self::General(Service::File), Security::Plaintext) => b"as-file",
            (Self::General(Service::File), Security::Tls) => b"as-file-s",
            (Self::General(Service::Print), Security::Plaintext) => b"as-netprt",
            (Self::General(Service::Print), Security::Tls) => b"as-netprt-s",
            (Self::General(Service::Database), Security::Plaintext) => b"as-database",
            (Self::General(Service::Database), Security::Tls) => b"as-database-s",
            (Self::General(Service::DataQueue), Security::Plaintext) => b"as-dtaq",
            (Self::General(Service::DataQueue), Security::Tls) => b"as-dtaq-s",
            (Self::General(Service::Command), Security::Plaintext) => b"as-rmtcmd",
            (Self::General(Service::Command), Security::Tls) => b"as-rmtcmd-s",
        }
    }
}

/// Fixed failure classifications retain neither the reply nor an external cause.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Length,
    Rejected,
    InvalidPort,
}
impl Error {
    /// Return a stable classification without formatting received bytes.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Length => "length",
            Self::Rejected => "rejected",
            Self::InvalidPort => "invalid_port",
        }
    }
}
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
impl StdError for Error {}

/// Decode one complete mapper response; unusable signed ports are rejected before any socket can consume them.
pub fn decode_reply(bytes: &[u8]) -> Result<NonZeroU16, Error> {
    let [lead, a, b, c, d] = bytes else {
        return Err(Error::Length);
    };
    if *lead != b'+' {
        return Err(Error::Rejected);
    }
    let value = i32::from_be_bytes([*a, *b, *c, *d]);
    u16::try_from(value)
        .ok()
        .and_then(NonZeroU16::new)
        .ok_or(Error::InvalidPort)
}
