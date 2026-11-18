//! Native settings use validated inputs and explicit authorization before reaching persistence.
mod access;
mod disk;
mod model;
mod store;

pub use access::{Actor, Authentication, Scope};
pub use model::{
    Configuration, DevicePattern, Endpoint, Identifier, Label, Security, Session, SessionKind,
    System,
};
pub use store::SettingsStore;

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
    DuplicateIdentifier,
    MissingSystem,
    SettingsNotFound,
    InvalidStorage,
    StorageUnavailable,
    StorageBusy,
    StorageLimit,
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
            Self::DuplicateIdentifier => "duplicate_identifier",
            Self::MissingSystem => "missing_system",
            Self::SettingsNotFound => "settings_not_found",
            Self::InvalidStorage => "invalid_storage",
            Self::StorageUnavailable => "storage_unavailable",
            Self::StorageBusy => "storage_busy",
            Self::StorageLimit => "storage_limit",
        }
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for SettingsError {}

/// Both outcomes mean the snapshot was replaced and can be used immediately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitStatus {
    DirectorySynced,
    DirectorySyncUnconfirmed,
}
