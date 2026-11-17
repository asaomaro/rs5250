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
