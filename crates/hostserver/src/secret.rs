//! Own only the buffers this crate can erase; caller copies and OS/register copies remain outside this guarantee.
use std::fmt;
use zeroize::{Zeroize, Zeroizing};

pub struct SecretBytes {
    bytes: Zeroizing<Vec<u8>>,
}
impl SecretBytes {
    /// Transfer an existing allocation without making another plaintext copy.
    pub fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes: Zeroizing::new(bytes),
        }
    }
    /// Explicitly borrow contents for a protocol consumer, never implicit formatting.
    pub fn expose(&self) -> &[u8] {
        self.bytes.as_slice()
    }
    /// Inspect the logical byte count.
    pub fn len(&self) -> usize {
        self.bytes.len()
    }
    /// Account for retained spare storage when another native owner admits this allocation.
    pub(crate) fn capacity(&self) -> usize {
        self.bytes.capacity()
    }
    /// Inspect whether this owner has a value.
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
    /// Erase owned storage early and leave an empty owner.
    pub fn clear(&mut self) {
        self.bytes.zeroize();
    }
}
impl fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretBytes { redacted }")
    }
}
impl fmt::Display for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretBytes { redacted }")
    }
}

/// Move an admitted prefix to its next allocation so the previous allocation is erased.
#[cfg(feature = "client")]
pub(crate) fn extend_zeroizing(
    body: &mut Zeroizing<Vec<u8>>,
    bytes: &[u8],
    cap: usize,
) -> Result<(), crate::error::Error> {
    use crate::error::{Error, ErrorKind as E};
    let size = body
        .len()
        .checked_add(bytes.len())
        .filter(|size| *size <= cap)
        .ok_or_else(|| Error::new(E::InvalidLimit))?;
    if size > body.capacity() {
        let capacity = size.checked_next_power_of_two().unwrap_or(cap).min(cap);
        let mut grown = Zeroizing::new(Vec::new());
        grown
            .try_reserve_exact(capacity)
            .map_err(|_| Error::new(E::AllocationFailed))?;
        grown.extend_from_slice(body);
        *body = grown;
    }
    body.extend_from_slice(bytes);
    Ok(())
}
