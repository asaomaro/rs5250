use super::{
    Configuration, Identifier, SettingsError,
    secret::{MAX_CREDENTIAL_BYTES, Sealed},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

pub(super) const DOCUMENT: &[u8] = b"server-settings";

/// Only an authorized editor of shared settings can save printer output policy.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrinterPolicy {
    pub auto_pdf_directory: Option<PathBuf>,
    pub auto_print: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_print_printer: Option<String>,
}

/// Validates an OS printer queue name against option injection and control characters.
pub(crate) fn validate_printer_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'@' | b'-'))
}

impl PrinterPolicy {
    fn validate(&self) -> Result<(), SettingsError> {
        if let Some(directory) = &self.auto_pdf_directory
            && (!directory.is_absolute()
                || !directory
                    .to_str()
                    .is_some_and(|text| text.len() <= 1024 && !text.chars().any(char::is_control)))
        {
            return Err(SettingsError::InvalidTrustedSetting);
        }
        if let Some(printer) = &self.auto_print_printer
            && !validate_printer_name(printer)
        {
            return Err(SettingsError::InvalidTrustedSetting);
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(
    rename_all = "snake_case",
    tag = "kind",
    content = "value",
    deny_unknown_fields
)]
pub(super) enum Credential {
    Ciphertext(Sealed),
    Environment(String),
}

impl Credential {
    fn validate(&self) -> Result<(), SettingsError> {
        match self {
            Self::Ciphertext(sealed) => sealed.validate(MAX_CREDENTIAL_BYTES),
            Self::Environment(name) => validate_provider(name),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CredentialRecord {
    pub system: Identifier,
    pub credential: Credential,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PrinterRecord {
    pub session: Identifier,
    pub policy: PrinterPolicy,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SharedConfiguration {
    pub configuration: Configuration,
    pub credentials: Vec<CredentialRecord>,
    pub printers: Vec<PrinterRecord>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub webhook_secrets: BTreeMap<Identifier, Sealed>,
    pub key_check: Option<Sealed>,
}

impl SharedConfiguration {
    pub fn validate(&self) -> Result<(), SettingsError> {
        self.configuration.validate()?;
        let systems: BTreeSet<_> = self.configuration.systems.iter().map(|s| &s.id).collect();
        let printers: BTreeSet<_> = self
            .configuration
            .sessions
            .iter()
            .filter(|session| session.kind == super::SessionKind::Printer)
            .map(|s| &s.id)
            .collect();
        let webhook_sessions: BTreeSet<_> = self
            .configuration
            .sessions
            .iter()
            .filter(|session| session.webhook.is_some())
            .map(|s| &s.id)
            .collect();
        let mut owners = BTreeSet::new();
        for record in &self.credentials {
            if !systems.contains(&record.system) || !owners.insert(&record.system) {
                return Err(SettingsError::InvalidTrustedSetting);
            }
            record.credential.validate()?;
        }
        owners.clear();
        for record in &self.printers {
            if !printers.contains(&record.session) || !owners.insert(&record.session) {
                return Err(SettingsError::InvalidTrustedSetting);
            }
            record.policy.validate()?;
        }
        for (session_id, sealed) in &self.webhook_secrets {
            if !webhook_sessions.contains(session_id) {
                return Err(SettingsError::InvalidTrustedSetting);
            }
            sealed.validate(MAX_CREDENTIAL_BYTES)?;
        }
        if self.has_ciphertext() != self.key_check.is_some() {
            return Err(SettingsError::InvalidStorage);
        }
        if let Some(check) = &self.key_check {
            check.validate(64)?;
        }
        Ok(())
    }

    pub fn has_ciphertext(&self) -> bool {
        !self.webhook_secrets.is_empty()
            || self
                .credentials
                .iter()
                .any(|record| matches!(record.credential, Credential::Ciphertext(_)))
    }
}

const RESERVED_SECRET_ENV_VARS: &[&str] = &[
    "TS5250_STATE_KEY",
    "RS5250_STATE_KEY",
    "RS5250_BEARER",
    "TS5250_BEARER",
    "RS5250_API_TOKEN",
    "TS5250_API_TOKEN",
];

fn is_reserved_secret_env(name: &str) -> bool {
    RESERVED_SECRET_ENV_VARS
        .iter()
        .any(|reserved| name.eq_ignore_ascii_case(reserved))
}

pub(super) fn validate_provider(name: &str) -> Result<(), SettingsError> {
    let mut bytes = name.bytes();
    if name.len() <= 64
        && !is_reserved_secret_env(name)
        && bytes
            .next()
            .is_some_and(|first| first.is_ascii_uppercase() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
    {
        Ok(())
    } else {
        Err(SettingsError::InvalidProviderName)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_provider_blocks_reserved_secret_env_vars() {
        assert!(validate_provider("MY_IBMI_PASSWORD").is_ok());
        assert!(validate_provider("_CUSTOM_CRED_1").is_ok());

        for reserved in [
            "TS5250_STATE_KEY",
            "RS5250_STATE_KEY",
            "RS5250_BEARER",
            "TS5250_BEARER",
            "RS5250_API_TOKEN",
            "TS5250_API_TOKEN",
            "ts5250_state_key",
            "Rs5250_Api_Token",
        ] {
            assert_eq!(
                validate_provider(reserved),
                Err(SettingsError::InvalidProviderName),
                "{reserved}"
            );
        }
    }
}
