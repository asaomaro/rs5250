//! Display diagnostics carry only categories and public bounds, never host text or byte operands.
use crate::screen::error::ScreenError;
use std::fmt;

/// Display-owned allocation and protocol costs are separate from wire buffering and Screen resources.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayResource {
    InputBytes,
    Commands,
    FieldControls,
    Effects,
    SavedBytes,
    ReplyBytes,
    RetainedBytes,
    WorkingBytes,
}
/// Unsupported contexts remain explicit rather than projecting a fictitious SBCS result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsupportedFeature {
    DbcsProjection,
    Opcode,
    RecordHeader,
    Command,
    Order,
    WriteControl,
    FieldControl,
    ExtendedAttribute,
    StartOfHeader,
    NestedMessage,
    SelectionSnapshot,
}
/// A finite nonrecursive cause preserves failure metadata when a continuation must be discarded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContinuationFailure {
    Encoding,
    ReplyCapacity,
    InvalidFrame,
    InvalidSavedPayload,
    MalformedRecord,
    Truncated {
        offset: usize,
    },
    InvalidAddress {
        offset: usize,
    },
    InvalidOrder {
        offset: usize,
    },
    InvalidField {
        offset: usize,
    },
    UnsupportedFeature(UnsupportedFeature),
    Screen(ScreenError),
    Limit {
        resource: DisplayResource,
        limit: usize,
    },
    Busy,
    NotAwaitingMessage,
}
/// Fixed payload-free failures are safe to report from future private frame operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayError {
    Busy,
    NotAwaitingMessage,
    ContinuationFailed {
        cause: ContinuationFailure,
    },
    Encoding,
    ReplyCapacity,
    InvalidFrame,
    InvalidSavedPayload,
    MalformedRecord,
    Truncated {
        offset: usize,
    },
    InvalidAddress {
        offset: usize,
    },
    InvalidOrder {
        offset: usize,
    },
    InvalidField {
        offset: usize,
    },
    UnsupportedFeature(UnsupportedFeature),
    Screen(ScreenError),
    Limit {
        resource: DisplayResource,
        limit: usize,
    },
}
impl From<ScreenError> for DisplayError {
    /// Keep the screen owner's fixed vocabulary without wrapping dynamic causes.
    fn from(value: ScreenError) -> Self {
        Self::Screen(value)
    }
}
impl fmt::Display for DisplayError {
    /// Only fixed categories and numeric bounds reach formatted diagnostics.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => f.write_str("display is awaiting message acknowledgement"),
            Self::NotAwaitingMessage => f.write_str("display has no message to acknowledge"),
            Self::ContinuationFailed { cause } => {
                write!(f, "fatal display continuation failure: {cause:?}")
            }
            Self::Encoding => f.write_str("display encoding rejected"),
            Self::ReplyCapacity => f.write_str("display reply capacity exceeded"),
            Self::InvalidFrame => f.write_str("invalid display frame"),
            Self::InvalidSavedPayload => f.write_str("invalid native saved display payload"),
            Self::MalformedRecord => f.write_str("malformed display record"),
            Self::Truncated { offset } => write!(f, "truncated display operand at {offset}"),
            Self::InvalidAddress { offset } => write!(f, "invalid display address at {offset}"),
            Self::InvalidOrder { offset } => write!(f, "invalid display order at {offset}"),
            Self::InvalidField { offset } => write!(f, "invalid display field at {offset}"),
            Self::UnsupportedFeature(feature) => {
                write!(f, "unsupported display feature: {feature:?}")
            }
            Self::Screen(error) => write!(f, "display screen: {error}"),
            Self::Limit { resource, limit } => {
                write!(f, "display {resource:?} limit exceeded ({limit})")
            }
        }
    }
}
impl std::error::Error for DisplayError {}

impl DisplayError {
    /// Tag failed ack/resume without heap allocation or a recursive error object.
    pub(super) fn fatal_continuation(self) -> Self {
        let cause = match self {
            Self::Encoding => ContinuationFailure::Encoding,
            Self::ReplyCapacity => ContinuationFailure::ReplyCapacity,
            Self::InvalidFrame => ContinuationFailure::InvalidFrame,
            Self::InvalidSavedPayload => ContinuationFailure::InvalidSavedPayload,
            Self::MalformedRecord => ContinuationFailure::MalformedRecord,
            Self::Truncated { offset } => ContinuationFailure::Truncated { offset },
            Self::InvalidAddress { offset } => ContinuationFailure::InvalidAddress { offset },
            Self::InvalidOrder { offset } => ContinuationFailure::InvalidOrder { offset },
            Self::InvalidField { offset } => ContinuationFailure::InvalidField { offset },
            Self::UnsupportedFeature(v) => ContinuationFailure::UnsupportedFeature(v),
            Self::Screen(v) => ContinuationFailure::Screen(v),
            Self::Limit { resource, limit } => ContinuationFailure::Limit { resource, limit },
            Self::Busy => ContinuationFailure::Busy,
            Self::NotAwaitingMessage => ContinuationFailure::NotAwaitingMessage,
            Self::ContinuationFailed { cause } => cause,
        };
        Self::ContinuationFailed { cause }
    }
}
