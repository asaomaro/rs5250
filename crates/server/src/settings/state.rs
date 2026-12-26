use super::{Identifier, Label, PlainSecret, SettingsError, secret::Sealed, store::Owner};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeSet;

pub(super) const DOCUMENT: &[u8] = b"personal-state";
pub(super) const MAX_MACRO_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    pub theme: Theme,
    #[serde(deserialize_with = "deserialize_font")]
    font_points: u8,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            font_points: 12,
        }
    }
}

impl Appearance {
    /// The same range is enforced for in-memory updates and persisted input.
    pub fn new(theme: Theme, font_points: u8) -> Result<Self, SettingsError> {
        validate_font(font_points)?;
        Ok(Self { theme, font_points })
    }

    /// The display consumes the approved point size.
    pub fn font_points(self) -> u8 {
        self.font_points
    }
}

fn validate_font(points: u8) -> Result<(), SettingsError> {
    if (8..=48).contains(&points) {
        Ok(())
    } else {
        Err(SettingsError::InvalidAppearance)
    }
}

fn deserialize_font<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    let points = u8::deserialize(deserializer)?;
    validate_font(points).map_err(serde::de::Error::custom)?;
    Ok(points)
}

/// The recording consumer supplies its versioned payload explicitly.
pub struct MacroPayload(pub(super) PlainSecret);

impl MacroPayload {
    /// Hold recorded data under a bounded erasing owner until it can be sealed.
    pub fn new(bytes: Vec<u8>) -> Result<Self, SettingsError> {
        PlainSecret::with_limit(bytes, MAX_MACRO_BYTES).map(Self)
    }

    /// Borrow only for an authorized recording consumer.
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

/// Public metadata contains only the name and ID.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MacroSummary {
    pub id: Identifier,
    pub label: Label,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PlainMacroPayload {
    pub plain: Vec<u8>,
}

/// Macros containing secrets are sealed with the master key; non-secret macros may be stored unsealed.
#[derive(Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum StoredMacroPayload {
    Sealed(Sealed),
    Plain(PlainMacroPayload),
}

impl StoredMacroPayload {
    pub(super) fn is_sealed(&self) -> bool {
        matches!(self, Self::Sealed(_))
    }

    pub(super) fn validate(&self, limit: usize) -> Result<(), SettingsError> {
        match self {
            Self::Sealed(sealed) => sealed.validate(limit),
            Self::Plain(plain) => {
                if plain.plain.len() <= limit {
                    Ok(())
                } else {
                    Err(SettingsError::InvalidStorage)
                }
            }
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MacroRecord {
    pub summary: MacroSummary,
    pub payload: StoredMacroPayload,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PersonalState {
    pub owner: Owner,
    pub appearance: Appearance,
    pub macros: Vec<MacroRecord>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PersonalStates {
    pub entries: Vec<PersonalState>,
    pub key_check: Option<Sealed>,
}

impl PersonalStates {
    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.entries.len() > 1024 {
            return Err(SettingsError::StorageLimit);
        }
        let mut owners = BTreeSet::new();
        for entry in &self.entries {
            if !owners.insert(entry.owner.key()) {
                return Err(SettingsError::DuplicateIdentifier);
            }
            if entry.macros.len() > 1024 {
                return Err(SettingsError::StorageLimit);
            }
            let mut macros = BTreeSet::new();
            for record in &entry.macros {
                if !macros.insert(&record.summary.id) {
                    return Err(SettingsError::DuplicateIdentifier);
                }
                record.payload.validate(MAX_MACRO_BYTES)?;
            }
        }
        if self.has_sealed_macros() != self.key_check.is_some() {
            return Err(SettingsError::InvalidStorage);
        }
        if let Some(check) = &self.key_check {
            check.validate(64)?;
        }
        Ok(())
    }

    pub fn has_sealed_macros(&self) -> bool {
        self.entries
            .iter()
            .any(|entry| entry.macros.iter().any(|record| record.payload.is_sealed()))
    }

    pub fn entry(&self, owner: &Owner) -> Option<&PersonalState> {
        self.entries
            .iter()
            .find(|entry| entry.owner.key() == owner.key())
    }

    pub fn edit(&mut self, owner: Owner) -> Result<&mut PersonalState, SettingsError> {
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.owner.key() == owner.key())
        {
            return Ok(&mut self.entries[index]);
        }
        if self.entries.len() >= 1024 {
            return Err(SettingsError::StorageLimit);
        }
        self.entries.push(PersonalState {
            owner,
            appearance: Appearance::default(),
            macros: Vec::new(),
        });
        self.entries.last_mut().ok_or(SettingsError::InvalidStorage)
    }
}
