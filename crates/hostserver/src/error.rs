//! Fixed domain failures never retain a received payload or an external diagnostic cause.
use std::{error::Error as StdError, fmt};

macro_rules! kinds {
    ($($name:ident => $code:literal),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum ErrorKind { $($name),+ }
        impl ErrorKind {
            /// Return a closed classification suitable for receipts without input values.
            pub const fn code(self) -> &'static str {
                match self { $(Self::$name => $code),+ }
            }
        }
    };
}
kinds! {
    InvalidHeader => "invalid_header",
    InvalidLength => "invalid_length",
    Truncated => "truncated",
    TrailingData => "trailing_data",
    FrameLimit => "frame_limit",
    ParameterLimit => "parameter_limit",
    DiagnosticLimit => "diagnostic_limit",
    DuplicateParameter => "duplicate_parameter",
    MissingParameter => "missing_parameter",
    UnexpectedReply => "unexpected_reply",
    UnsupportedLevel => "unsupported_level",
    UnsupportedService => "unsupported_service",
    InvalidUserId => "invalid_user_id",
    InvalidPassword => "invalid_password",
    InvalidUtf16 => "invalid_utf16",
    InvalidSubstitute => "invalid_substitute",
    InvalidFactor => "invalid_factor",
    UnsupportedFactor => "unsupported_factor",
    InvalidDiagnostic => "invalid_diagnostic",
    AllocationFailed => "allocation_failed",
    InvalidLimit => "invalid_limit",
    InvalidField => "invalid_field",
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Error {
    kind: ErrorKind,
}
impl Error {
    /// Construct only a domain classification, never a payload or free-form message.
    pub const fn new(kind: ErrorKind) -> Self {
        Self { kind }
    }
    /// Inspect the classification without exposing a hidden cause.
    pub const fn kind(self) -> ErrorKind {
        self.kind
    }
}
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind.code())
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind.code())
    }
}
impl StdError for Error {}
