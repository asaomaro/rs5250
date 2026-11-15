//! Fixed diagnostics keep future screen text, raw bytes and queries out of error reporting.
use std::fmt;

/// Screen costs are distinct from connection buffers and wire event budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum ScreenResource {
    Cells,
    Fields,
    RawBytes,
    TextBytes,
    QueryBytes,
    Matches,
    Work,
}
impl ScreenResource {
    /// Exhaustive resource inventory keeps counters aligned with their typed keys.
    pub const ALL: [Self; 7] = [
        Self::Cells,
        Self::Fields,
        Self::RawBytes,
        Self::TextBytes,
        Self::QueryBytes,
        Self::Matches,
        Self::Work,
    ];
}

/// Payload-free failures are safe to retain in diagnostics even for hidden fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenError {
    InvalidGeometry,
    InvalidPosition,
    InvalidAttribute,
    InvalidModel,
    InvalidQuery,
    InvalidField,
    Protected,
    KeyboardInput,
    CharacterClass,
    Encoding,
    DbcsRequired,
    InvalidChecksumInput,
    Limit {
        resource: ScreenResource,
        limit: usize,
    },
}
impl fmt::Display for ScreenError {
    /// Emit only fixed categories and public resource limits, never caller content.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidGeometry => f.write_str("invalid screen geometry"),
            Self::InvalidPosition => f.write_str("invalid screen position"),
            Self::InvalidAttribute => f.write_str("invalid display attribute"),
            Self::InvalidModel => f.write_str("invalid screen model"),
            Self::InvalidQuery => f.write_str("invalid screen query"),
            Self::InvalidField => f.write_str("invalid screen field"),
            Self::Protected => f.write_str("protected screen field"),
            Self::KeyboardInput => f.write_str("keyboard input rejected"),
            Self::CharacterClass => f.write_str("character class rejected"),
            Self::Encoding => f.write_str("screen character encoding rejected"),
            Self::DbcsRequired => f.write_str("double-byte character required"),
            Self::InvalidChecksumInput => f.write_str("invalid host checksum input"),
            Self::Limit { resource, limit } => {
                write!(f, "screen {resource:?} limit exceeded ({limit})")
            }
        }
    }
}
impl std::error::Error for ScreenError {}
