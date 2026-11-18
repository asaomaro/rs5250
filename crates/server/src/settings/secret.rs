//! Secrets are opened only for an authorized consumer and never appear in the public projection.
use super::{Identifier, SettingsError};
use ring::{
    aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::fmt;
use zeroize::Zeroizing;

pub(super) const MAX_CREDENTIAL_BYTES: usize = 4096;
const TAG_BYTES: usize = 16;
const CHECK: &[u8] = b"ts5250.settings.key.v1";

/// An explicitly provided encryption key.
pub struct SecretKey(Zeroizing<[u8; 32]>);

impl SecretKey {
    /// Transfer the usable key into the settings owner.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// Admit the new settings key format used by application startup.
    pub fn from_hex(value: &str) -> Result<Self, SettingsError> {
        if value.len() != 64 || !value.as_bytes().iter().all(u8::is_ascii_hexdigit) {
            return Err(SettingsError::InvalidKey);
        }
        let mut bytes = Zeroizing::new([0; 32]);
        let (pairs, _) = value.as_bytes().as_chunks::<2>();
        for (destination, hex) in bytes.iter_mut().zip(pairs) {
            let pair = std::str::from_utf8(hex).map_err(|_| SettingsError::InvalidKey)?;
            *destination = u8::from_str_radix(pair, 16).map_err(|_| SettingsError::InvalidKey)?;
        }
        Ok(Self(bytes))
    }

    fn key(&self) -> Result<LessSafeKey, SettingsError> {
        UnboundKey::new(&AES_256_GCM, &self.0[..])
            .map(LessSafeKey::new)
            .map_err(|_| SettingsError::InvalidKey)
    }

    pub(super) fn check_document(
        &self,
        check: &Sealed,
        document: &'static [u8],
    ) -> Result<(), SettingsError> {
        let opened = self.open(check, &aad(b"key_check", document, None, None), CHECK.len())?;
        if opened.as_bytes() == CHECK {
            Ok(())
        } else {
            Err(SettingsError::SecretAuthentication)
        }
    }

    pub(super) fn seal_check(&self, document: &'static [u8]) -> Result<Sealed, SettingsError> {
        self.seal(CHECK, &aad(b"key_check", document, None, None))
    }

    pub(super) fn seal(&self, bytes: &[u8], aad: &[u8]) -> Result<Sealed, SettingsError> {
        let mut nonce = [0; 12];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| SettingsError::SecretUnavailable)?;
        let mut payload = Zeroizing::new(Vec::with_capacity(bytes.len() + TAG_BYTES));
        payload.extend_from_slice(bytes);
        self.key()?
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(aad),
                &mut *payload,
            )
            .map_err(|_| SettingsError::SecretUnavailable)?;
        Ok(Sealed {
            nonce,
            ciphertext: std::mem::take(&mut *payload),
        })
    }

    pub(super) fn open(
        &self,
        sealed: &Sealed,
        aad: &[u8],
        limit: usize,
    ) -> Result<PlainSecret, SettingsError> {
        sealed.validate(limit)?;
        let mut owned = Zeroizing::new(sealed.ciphertext.clone());
        let length = self
            .key()?
            .open_in_place(
                Nonce::assume_unique_for_key(sealed.nonce),
                Aad::from(aad),
                &mut owned,
            )
            .map_err(|_| SettingsError::SecretAuthentication)?
            .len();
        owned.truncate(length);
        Ok(PlainSecret(owned))
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey { redacted }")
    }
}

/// A plaintext value is borrowed explicitly and erased with its owned buffer.
pub struct PlainSecret(Zeroizing<Vec<u8>>);

impl PlainSecret {
    /// Own a credential supplied by the operator or the explicit environment provider.
    pub fn new(bytes: Vec<u8>) -> Result<Self, SettingsError> {
        Self::with_limit(bytes, MAX_CREDENTIAL_BYTES)
    }

    pub(super) fn with_limit(bytes: Vec<u8>, limit: usize) -> Result<Self, SettingsError> {
        let bytes = Zeroizing::new(bytes);
        if bytes.len() > limit {
            return Err(SettingsError::StorageLimit);
        }
        Ok(Self(bytes))
    }

    /// Borrow the credential only for connection or application execution.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for PlainSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PlainSecret { redacted }")
    }
}

/// The request supplies plaintext or an explicit environment variable name.
pub enum CredentialInput<'a> {
    Store(&'a PlainSecret),
    Environment(&'a str),
    Remove,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sealed {
    nonce: [u8; 12],
    ciphertext: Vec<u8>,
}

impl Sealed {
    pub(super) fn validate(&self, limit: usize) -> Result<(), SettingsError> {
        if (TAG_BYTES..=limit + TAG_BYTES).contains(&self.ciphertext.len()) {
            Ok(())
        } else {
            Err(SettingsError::InvalidStorage)
        }
    }
}

pub(super) fn aad(
    purpose: &'static [u8],
    document: &'static [u8],
    owner: Option<&Identifier>,
    record: Option<&Identifier>,
) -> Vec<u8> {
    let mut value = b"ts5250.settings.v1".to_vec();
    for part in [
        purpose,
        document,
        owner.map_or(&[], |id| id.as_str().as_bytes()),
        record.map_or(&[], |id| id.as_str().as_bytes()),
    ] {
        // Identifiers have a 64-byte bound and each fixed domain string is shorter.
        value.push(part.len() as u8);
        value.extend_from_slice(part);
    }
    value
}
