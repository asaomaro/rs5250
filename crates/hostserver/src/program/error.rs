//! Local program validation failures retain neither values nor external causes.
use std::{error::Error as StdError, fmt};
/// Stable classifications for preflight, allocation and exact value conversion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    InvalidDefinition,
    InvalidPcml,
    InvalidXml,
    UnsupportedXml,
    InvalidFrame,
    UnexpectedReply,
    InvalidRecord,
    InvalidDiagnostic,
    Unsupported,
    InvalidLimit,
    Limit,
    Overflow,
    AllocationFailed,
    InvalidName,
    InvalidProcedure,
    UnsupportedCcsid,
    InvalidText,
    InvalidValue,
    InvalidWidth,
    InvalidDecimal,
    PrecisionOverflow,
    UnsupportedCapability,
    InvalidParameter,
    InvalidPassMode,
    InvalidCompression,
    OutputTooSmall,
}
impl ErrorKind {
    /// Return a fixed machine-readable code without caller data.
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidDefinition => "invalid_definition",
            Self::InvalidPcml => "invalid_pcml",
            Self::InvalidXml => "invalid_xml",
            Self::UnsupportedXml => "unsupported_xml",
            Self::InvalidFrame => "invalid_frame",
            Self::UnexpectedReply => "unexpected_reply",
            Self::InvalidRecord => "invalid_record",
            Self::InvalidDiagnostic => "invalid_diagnostic",
            Self::Unsupported => "unsupported",
            Self::InvalidLimit => "invalid_limit",
            Self::Limit => "limit",
            Self::Overflow => "overflow",
            Self::AllocationFailed => "allocation_failed",
            Self::InvalidName => "invalid_name",
            Self::InvalidProcedure => "invalid_procedure",
            Self::UnsupportedCcsid => "unsupported_ccsid",
            Self::InvalidText => "invalid_text",
            Self::InvalidValue => "invalid_value",
            Self::InvalidWidth => "invalid_width",
            Self::InvalidDecimal => "invalid_decimal",
            Self::PrecisionOverflow => "precision_overflow",
            Self::UnsupportedCapability => "unsupported_capability",
            Self::InvalidParameter => "invalid_parameter",
            Self::InvalidPassMode => "invalid_pass_mode",
            Self::InvalidCompression => "invalid_compression",
            Self::OutputTooSmall => "output_too_small",
        }
    }
}
/// Payload-free error; formatting is safe even when the rejected value is secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramError {
    kind: ErrorKind,
}
impl ProgramError {
    /// Construct a fixed classification.
    pub const fn new(kind: ErrorKind) -> Self {
        Self { kind }
    }
    /// Inspect the local failure category.
    pub const fn kind(self) -> ErrorKind {
        self.kind
    }
}
impl From<ErrorKind> for ProgramError {
    fn from(kind: ErrorKind) -> Self {
        Self::new(kind)
    }
}
impl From<crate::numeric::NumericError> for ProgramError {
    fn from(error: crate::numeric::NumericError) -> Self {
        use crate::numeric::NumericError;
        Self::new(match error {
            NumericError::InvalidDecimal => ErrorKind::InvalidDecimal,
            NumericError::PrecisionOverflow => ErrorKind::PrecisionOverflow,
            NumericError::InvalidWidth => ErrorKind::InvalidWidth,
            NumericError::OutputTooSmall => ErrorKind::OutputTooSmall,
            NumericError::Overflow => ErrorKind::Overflow,
            NumericError::AllocationFailed => ErrorKind::AllocationFailed,
        })
    }
}
impl fmt::Display for ProgramError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind.code())
    }
}
impl StdError for ProgramError {}
pub type Result<T> = std::result::Result<T, ProgramError>;
