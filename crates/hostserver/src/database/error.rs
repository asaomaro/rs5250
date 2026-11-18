//! Closed local errors never retain SQL, values, names, raw bytes, or external causes.
use crate::numeric::NumericError;
use std::{error::Error, fmt};

/// Local classification is separate from host diagnostics and delivery/completion state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatabaseErrorKind {
    InvalidFrame,
    UnexpectedReply,
    UnsupportedCompression,
    InvalidInput,
    InvalidLength,
    Overflow,
    Limit,
    Allocation,
    UnsupportedType,
    UnsupportedCcsid,
    InvalidValue,
    MappingError,
    UnsupportedCapability,
    StaleResource,
    CancelNotActive,
    CancelAlreadyRequested,
    WrongOwner,
    Busy,
    Closed,
    Internal,
    OutputTooSmall,
    PrecisionOverflow,
}
impl DatabaseErrorKind {
    /// Return a fixed machine code without rejected input.
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidFrame => "invalid_frame",
            Self::UnexpectedReply => "unexpected_reply",
            Self::UnsupportedCompression => "unsupported_compression",
            Self::InvalidInput => "invalid_input",
            Self::InvalidLength => "invalid_length",
            Self::Overflow => "overflow",
            Self::Limit => "limit",
            Self::Allocation => "allocation",
            Self::UnsupportedType => "unsupported_type",
            Self::UnsupportedCcsid => "unsupported_ccsid",
            Self::InvalidValue => "invalid_value",
            Self::MappingError => "mapping_error",
            Self::UnsupportedCapability => "unsupported_capability",
            Self::StaleResource => "stale_resource",
            Self::CancelNotActive => "cancel_not_active",
            Self::CancelAlreadyRequested => "cancel_already_requested",
            Self::WrongOwner => "wrong_owner",
            Self::Busy => "busy",
            Self::Closed => "closed",
            Self::Internal => "internal",
            Self::OutputTooSmall => "output_too_small",
            Self::PrecisionOverflow => "precision_overflow",
        }
    }
}
/// Payload-free error: callers explicitly borrow host diagnostics from a separate owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatabaseError {
    kind: DatabaseErrorKind,
}
impl DatabaseError {
    /// Construct a fixed local classification.
    pub const fn new(kind: DatabaseErrorKind) -> Self {
        Self { kind }
    }
    /// Inspect the classification without an external cause chain.
    pub const fn kind(self) -> DatabaseErrorKind {
        self.kind
    }
}
impl From<DatabaseErrorKind> for DatabaseError {
    fn from(kind: DatabaseErrorKind) -> Self {
        Self::new(kind)
    }
}
impl From<NumericError> for DatabaseError {
    fn from(error: NumericError) -> Self {
        Self::new(match error {
            NumericError::InvalidDecimal => DatabaseErrorKind::InvalidValue,
            NumericError::PrecisionOverflow => DatabaseErrorKind::PrecisionOverflow,
            NumericError::InvalidWidth => DatabaseErrorKind::InvalidLength,
            NumericError::OutputTooSmall => DatabaseErrorKind::OutputTooSmall,
            NumericError::Overflow => DatabaseErrorKind::Overflow,
            NumericError::AllocationFailed => DatabaseErrorKind::Allocation,
        })
    }
}
impl fmt::Display for DatabaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind.code())
    }
}
impl Error for DatabaseError {}
pub type Result<T> = std::result::Result<T, DatabaseError>;
