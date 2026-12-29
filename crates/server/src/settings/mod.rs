//! Native settings use validated inputs and explicit authorization before reaching persistence.
mod access;
pub(crate) mod accounts;
mod association;
mod disk;
mod model;
mod printer;
mod secret;
mod shared;
mod state;
mod store;

pub use access::{Actor, Authentication, Scope};
pub use accounts::initialize_accounts;
pub(crate) use accounts::{deserialize_object, deserialize_objects};
pub use association::{AssociatedDeviceName, SavedAssociation};
#[cfg(test)]
pub(crate) use disk::WriteFault;
pub(crate) use model::DisplaySpec;
pub use model::{
    Configuration, DevicePattern, DisplayHost, Endpoint, Identifier, Label, SavedDisplayOptions,
    SavedWebhook, Security, Session, SessionKind, System, VtEncoding,
};
pub(crate) use printer::SCS_LIMITS;
pub use printer::{PrinterOutputMode, SavedPrinterOptions};
pub use secret::{CredentialInput, PlainSecret, SecretKey};
pub use shared::PrinterPolicy;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(crate) use shared::validate_printer_name;
pub use state::{Appearance, MacroPayload, MacroSummary, Theme};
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
    InvalidDisplayOptions,
    InvalidPrinterOptions,
    InvalidAssociation,
    DuplicateIdentifier,
    MissingSystem,
    SettingsNotFound,
    InvalidStorage,
    StorageUnavailable,
    StorageBusy,
    StorageLimit,
    InvalidKey,
    MissingKey,
    InvalidProviderName,
    SecretUnavailable,
    SecretAuthentication,
    InvalidTrustedSetting,
    InvalidAppearance,
    InvalidPassword,
    AccountsAlreadyInitialized,
    AccountsUninitialized,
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
            Self::InvalidDisplayOptions => "invalid_display_options",
            Self::InvalidPrinterOptions => "invalid_printer_options",
            Self::InvalidAssociation => "invalid_association",
            Self::DuplicateIdentifier => "duplicate_identifier",
            Self::MissingSystem => "missing_system",
            Self::SettingsNotFound => "settings_not_found",
            Self::InvalidStorage => "invalid_storage",
            Self::StorageUnavailable => "storage_unavailable",
            Self::StorageBusy => "storage_busy",
            Self::StorageLimit => "storage_limit",
            Self::InvalidKey => "invalid_key",
            Self::MissingKey => "missing_key",
            Self::InvalidProviderName => "invalid_provider_name",
            Self::SecretUnavailable => "secret_unavailable",
            Self::SecretAuthentication => "secret_authentication",
            Self::InvalidTrustedSetting => "invalid_trusted_setting",
            Self::InvalidAppearance => "invalid_appearance",
            Self::InvalidPassword => "invalid_password",
            Self::AccountsAlreadyInitialized => "accounts_already_initialized",
            Self::AccountsUninitialized => "accounts_uninitialized",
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
