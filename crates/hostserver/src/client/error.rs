//! Client failures preserve protocol progress, never external error text or connection identifiers.
use std::{error::Error as StdError, fmt};

/// The failing operation, independent of the remote endpoint's spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Prepare,
    Dns,
    Mapper,
    Tcp,
    Tls,
    Attributes,
    Seed,
    Authenticate,
    Exchange,
    DatabaseOpen,
    DatabaseAttributes,
    DatabaseExchange,
    CommandAttributes,
    Command,
    Program,
    Definition,
    Queue,
    Pcml,
    Close,
}
/// A write attempt is conservatively possibly delivered, including a zero-byte write failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Delivery {
    NotSent,
    PossiblySent,
    ReplyReceived,
}
/// All returned client failures close the affected conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    Closed,
}
/// Closed classifications exclude OS, DNS, TLS and received payload strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientErrorKind {
    InvalidConfig,
    Resolve,
    Connect,
    Tls,
    Timeout,
    UnexpectedEof,
    InvalidFrame,
    CorrelationMismatch,
    Limit,
    Allocation,
    Entropy,
    UnsupportedCapability,
    HostRejected,
    Closed,
}
/// Safe metadata for a failed conversation; no lower-level error is retained as a cause.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ClientError {
    kind: ClientErrorKind,
    phase: Phase,
    delivery: Delivery,
    host_return_code: Option<u32>,
}
impl ClientError {
    /// Construct a local failure after removing all external diagnostic text.
    pub(crate) const fn new(kind: ClientErrorKind, phase: Phase, delivery: Delivery) -> Self {
        Self {
            kind,
            phase,
            delivery,
            host_return_code: None,
        }
    }
    /// Preserve a completely interpreted host refusal separately from malformed frames.
    pub(crate) const fn host(phase: Phase, return_code: u32) -> Self {
        Self {
            kind: ClientErrorKind::HostRejected,
            phase,
            delivery: Delivery::ReplyReceived,
            host_return_code: Some(return_code),
        }
    }
    /// Inspect the fixed local classification.
    pub const fn kind(self) -> ClientErrorKind {
        self.kind
    }
    /// Inspect the operation at which the failure occurred.
    pub const fn phase(self) -> Phase {
        self.phase
    }
    /// Inspect conservative request delivery knowledge, not business completion.
    pub const fn delivery(self) -> Delivery {
        self.delivery
    }
    /// A failed or cancelled conversation is never returned to the caller as healthy.
    pub const fn connection_state(self) -> ConnectionState {
        ConnectionState::Closed
    }
    /// Explicitly inspect the numeric host refusal, if one was interpreted.
    pub const fn host_return_code(self) -> Option<u32> {
        self.host_return_code
    }
    /// Closing after an interpreted reply must not downgrade delivery knowledge.
    pub(crate) fn at_least(mut self, delivery: Delivery) -> Self {
        self.delivery = self.delivery.max(delivery);
        self
    }
}
impl fmt::Debug for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientError")
            .field("kind", &self.kind)
            .field("phase", &self.phase)
            .field("delivery", &self.delivery)
            .field("state", &ConnectionState::Closed)
            .field("host_return_code", &self.host_return_code)
            .finish()
    }
}
impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl StdError for ClientError {}

/// Map pure codec failures to bounded local classifications without keeping their inputs.
pub(crate) fn codec(error: crate::error::Error, phase: Phase, delivery: Delivery) -> ClientError {
    use crate::error::ErrorKind as E;
    let kind = match error.kind() {
        E::FrameLimit | E::ParameterLimit | E::DiagnosticLimit => ClientErrorKind::Limit,
        E::AllocationFailed => ClientErrorKind::Allocation,
        _ => ClientErrorKind::InvalidFrame,
    };
    ClientError::new(kind, phase, delivery)
}

/// Local credential admission is not evidence of a malformed received frame.
pub(crate) fn authentication(error: crate::error::Error, phase: Phase) -> ClientError {
    use crate::error::ErrorKind as E;
    let kind = match error.kind() {
        E::AllocationFailed => ClientErrorKind::Allocation,
        E::UnsupportedLevel | E::UnsupportedFactor | E::UnsupportedService => {
            ClientErrorKind::UnsupportedCapability
        }
        E::FrameLimit | E::ParameterLimit | E::DiagnosticLimit => ClientErrorKind::Limit,
        _ => ClientErrorKind::InvalidConfig,
    };
    ClientError::new(kind, phase, Delivery::NotSent)
}

/// Program parsers have their own fixed vocabulary; map only categories, never raw frames or external causes.
pub(crate) fn program(
    error: crate::program::error::ProgramError,
    phase: Phase,
    delivery: Delivery,
) -> ClientError {
    use crate::program::error::ErrorKind as E;
    let kind = match error.kind() {
        E::Limit | E::Overflow => ClientErrorKind::Limit,
        E::AllocationFailed => ClientErrorKind::Allocation,
        E::Unsupported | E::UnsupportedCapability | E::UnsupportedCcsid => {
            ClientErrorKind::UnsupportedCapability
        }
        _ if delivery == Delivery::NotSent => ClientErrorKind::InvalidConfig,
        _ => ClientErrorKind::InvalidFrame,
    };
    ClientError::new(kind, phase, delivery)
}
