//! Native settings use validated inputs and explicit authorization before reaching persistence.
mod access;
mod model;

pub use access::{Actor, Authentication, Scope};
pub use model::{
    DevicePattern, Endpoint, Identifier, Label, Security, Session, SessionKind, System,
};

use std::fmt;

/// Public failures carry a fixed category so diagnostics cannot reflect settings data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsError {
    Forbidden,
    InvalidIdentifier,
    InvalidLabel,
    InvalidHost,
    InvalidPort,
    InvalidDevicePattern,
}

impl SettingsError {
    /// Machine-readable classification for adapters.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Forbidden => "forbidden",
            Self::InvalidIdentifier => "invalid_identifier",
            Self::InvalidLabel => "invalid_label",
            Self::InvalidHost => "invalid_host",
            Self::InvalidPort => "invalid_port",
            Self::InvalidDevicePattern => "invalid_device_pattern",
        }
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for SettingsError {}
