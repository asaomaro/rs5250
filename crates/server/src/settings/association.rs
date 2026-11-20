//! Shapes accepted by the native display-to-printer setting.
use super::{Identifier, SettingsError};
use serde::{Deserialize, Deserializer, Serialize};

/// A named IBM i printer device that can appear in IBMASSOCPRT.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct AssociatedDeviceName(String);

impl AssociatedDeviceName {
    /// Saved device names are concrete ASCII host names, independent of device-generation patterns.
    pub fn new(value: &str) -> Result<Self, SettingsError> {
        if !(1..=10).contains(&value.len())
            || !value.bytes().all(|byte| {
                byte.is_ascii_uppercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'#' | b'$' | b'_' | b'@')
            })
        {
            return Err(SettingsError::InvalidAssociation);
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for AssociatedDeviceName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::new(&value).map_err(serde::de::Error::custom)
    }
}

/// Use an existing host device or let a saved printer session acquire its device.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SavedAssociation {
    Device { name: AssociatedDeviceName },
    Session { session: Identifier },
}
