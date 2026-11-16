//! Validated owners keep sign-on preparation distinct from password-level transformations.
//! AS400.setUserId/resolveUserId and 20261116-native-hostserver-auth-core D2 reject post-normalization truncation.
use super::conversion;
use crate::error::{Error, ErrorKind};
use std::fmt;
use zeroize::Zeroizing;

pub struct UserId {
    normalized: Zeroizing<String>,
    wire: Zeroizing<[u8; 10]>,
}
impl UserId {
    /// Reject the original unit bound before uppercase can expand its representation.
    pub fn new(value: &str) -> Result<Self, Error> {
        let count = value.encode_utf16().take(11).count();
        if count == 0 || count > 10 {
            return Err(Error::new(ErrorKind::InvalidUserId));
        }
        // Ten UTF16 units fit in forty UTF8 bytes; one reservation avoids abandoned reallocations.
        let mut normalized = Zeroizing::new(String::new());
        normalized
            .try_reserve_exact(40)
            .map_err(|_| Error::new(ErrorKind::AllocationFailed))?;
        let mut count = 0;
        for ch in value.chars().flat_map(char::to_uppercase) {
            count += ch.len_utf16();
            if count > 10 {
                return Err(Error::new(ErrorKind::InvalidUserId));
            }
            normalized.push(ch);
        }
        if normalized
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_digit)
        {
            if count == 10 {
                return Err(Error::new(ErrorKind::InvalidUserId));
            }
            normalized.insert(0, 'Q');
            count += 1;
        }
        let mut units = Zeroizing::new([0u16; 10]);
        for (slot, unit) in units.iter_mut().zip(normalized.encode_utf16()) {
            *slot = unit;
        }
        let wire = conversion::padded(&units[..count], false, ErrorKind::InvalidUserId)?;
        Ok(Self { normalized, wire })
    }
    /// Explicitly borrow normalized Unicode; this can differ from the protocol's national wire aliases.
    pub fn expose_normalized(&self) -> &str {
        self.normalized.as_str()
    }
    /// Explicitly borrow the padded, validated ten-byte sign-on representation.
    pub fn expose_wire(&self) -> &[u8; 10] {
        &self.wire
    }
}

pub struct Password {
    pub(super) value: Zeroizing<String>,
}
impl Password {
    /// Own the allocation before validation so even a rejected input follows the erasing Drop path.
    pub fn new(value: String) -> Result<Self, Error> {
        let value = Zeroizing::new(value);
        if value.encode_utf16().take(129).count() > 128 {
            return Err(Error::new(ErrorKind::InvalidPassword));
        }
        Ok(Self { value })
    }
}

pub struct Credentials {
    pub(super) user: UserId,
    pub(super) password: Password,
}
impl Credentials {
    /// Transfer validated owners without cloning either secret representation.
    pub fn new(user: UserId, password: Password) -> Self {
        Self { user, password }
    }
    /// Borrow the validated user for a handshake without exposing the password.
    pub fn user_id(&self) -> &UserId {
        &self.user
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordLevel {
    Level0,
    Level1,
    Level2,
    Level3,
    Level4,
}
impl TryFrom<u8> for PasswordLevel {
    type Error = Error;
    fn try_from(value: u8) -> Result<Self, Error> {
        match value {
            0 => Ok(Self::Level0),
            1 => Ok(Self::Level1),
            2 => Ok(Self::Level2),
            3 => Ok(Self::Level3),
            4 => Ok(Self::Level4),
            _ => Err(Error::new(ErrorKind::UnsupportedLevel)),
        }
    }
}
impl PasswordLevel {
    /// Return the negotiated numeric level without choosing a fallback.
    pub const fn number(self) -> u8 {
        match self {
            Self::Level0 => 0,
            Self::Level1 => 1,
            Self::Level2 => 2,
            Self::Level3 => 3,
            Self::Level4 => 4,
        }
    }
    /// Return the fixed protocol width for this explicit level.
    pub const fn substitute_len(self) -> usize {
        match self {
            Self::Level0 | Self::Level1 => 8,
            Self::Level2 | Self::Level3 => 20,
            Self::Level4 => 64,
        }
    }
}

pub struct Seed {
    bytes: Zeroizing<[u8; 8]>,
}
impl Seed {
    /// Entropy and freshness belong to the caller; no default or clock is consulted.
    pub fn new(bytes: [u8; 8]) -> Self {
        Self {
            bytes: Zeroizing::new(bytes),
        }
    }
    /// Explicitly borrow seed bytes for the protocol owner.
    pub fn expose(&self) -> &[u8; 8] {
        &self.bytes
    }
}

pub struct AdditionalFactor {
    value: Zeroizing<String>,
}
impl AdditionalFactor {
    /// Enforce a UTF-8 byte limit, preserving absent versus explicitly empty factors.
    pub fn new(value: String) -> Result<Self, Error> {
        let value = Zeroizing::new(value);
        if value.is_empty() || value.len() > 4096 {
            return Err(Error::new(ErrorKind::InvalidFactor));
        }
        Ok(Self { value })
    }
    /// Explicitly borrow the additional factor for the handshake owner.
    pub fn expose(&self) -> &str {
        self.value.as_str()
    }
}

macro_rules! redacted {
    ($($name:ident),+ $(,)?) => { $(
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(concat!(stringify!($name)," { redacted }")) }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(concat!(stringify!($name)," { redacted }")) }
        }
    )+ };
}
redacted!(UserId, Password, Credentials, Seed, AdditionalFactor);
