//! Explicit password-level selection; no entropy, password-level fallback, or network side effect.
use super::{
    conversion,
    credentials::{Credentials, PasswordLevel, Seed},
    des, sha,
};
use crate::{
    error::{Error, ErrorKind},
    secret::SecretBytes,
};
use std::fmt;
use zeroize::Zeroizing;

pub struct Substitute {
    level: PasswordLevel,
    bytes: SecretBytes,
}
impl Substitute {
    /// Take the erasing owner before rejecting an inconsistent password-level width.
    pub fn from_bytes(level: PasswordLevel, bytes: Vec<u8>) -> Result<Self, Error> {
        let bytes = SecretBytes::new(bytes);
        if bytes.len() != level.substitute_len() {
            return Err(Error::new(ErrorKind::InvalidSubstitute));
        }
        Ok(Self { level, bytes })
    }
    /// Keep the admitted level with its secret bytes.
    pub const fn level(&self) -> PasswordLevel {
        self.level
    }
    /// Explicitly borrow the substitute for protocol encoding.
    pub fn expose(&self) -> &[u8] {
        self.bytes.expose()
    }
}
impl fmt::Debug for Substitute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Substitute { redacted }")
    }
}
impl fmt::Display for Substitute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Substitute { redacted }")
    }
}

/// Compute one bounded protocol substitute from caller-owned explicit seeds.
pub fn password_substitute(
    credentials: &Credentials,
    level: PasswordLevel,
    client: &Seed,
    server: &Seed,
) -> Result<Substitute, Error> {
    let calculated = match level {
        PasswordLevel::Level0 | PasswordLevel::Level1 => {
            // DES uses a one-unit uppercase mapping; String's expanding uppercase would change its admitted alphabet.
            let password = &credentials.password.value;
            let mut units = Zeroizing::new(Vec::new());
            units
                .try_reserve_exact(10)
                .map_err(|_| Error::new(ErrorKind::AllocationFailed))?;
            if password.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                units.push(u16::from(b'Q'));
            }
            for unit in password.encode_utf16() {
                if units.len() == 10 {
                    return Err(Error::new(ErrorKind::InvalidPassword));
                }
                units.push(unit);
            }
            let mut wire = Zeroizing::new([0x40u8; 10]);
            for (index, &unit) in units.iter().enumerate() {
                wire[index] = conversion::forward(unit, true)
                    .ok_or(Error::new(ErrorKind::InvalidPassword))?;
            }
            let raw = des::calculate(
                credentials.user.expose_wire(),
                credentials.user.expose_normalized().encode_utf16().count(),
                &wire,
                units.len(),
                client.expose(),
                server.expose(),
            );
            let mut bytes = sha::output(8)?;
            bytes.copy_from_slice(&raw[..]);
            bytes
        }
        PasswordLevel::Level2 | PasswordLevel::Level3 => sha::level23(credentials, client, server)?,
        PasswordLevel::Level4 => sha::level4(credentials, client, server)?,
    };
    // Move the allocated secret without an additional plaintext Vec copy.
    let mut calculated = calculated;
    Substitute::from_bytes(level, std::mem::take(&mut *calculated))
}
