//! Data Queue entry values preserve host bytes and redact their default formatting.
use crate::{
    error::{Error, ErrorKind},
    secret::SecretBytes,
};
use std::fmt;
use zeroize::Zeroizing;

use super::attributes::MAX_KEY_BYTES;

/// An opaque key. Short keys retain the caller's original bytes.
#[derive(Debug)]
pub struct DataQueueKey(SecretBytes);
impl DataQueueKey {
    pub fn new(bytes: SecretBytes) -> Result<Self, Error> {
        if !(1..=MAX_KEY_BYTES).contains(&bytes.len()) {
            return Err(Error::new(ErrorKind::InvalidLength));
        }
        Ok(Self(bytes))
    }

    pub fn expose(&self) -> &[u8] {
        self.0.expose()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataQueueSearch {
    Equal,
    NotEqual,
    LessThan,
    LessOrEqual,
    GreaterThan,
    GreaterOrEqual,
}

/// Compare by raw key only when the caller selects a keyed search.
#[derive(Clone, Copy, Debug)]
pub enum DataQueueSelector<'a> {
    Unkeyed,
    Keyed {
        search: DataQueueSearch,
        key: &'a DataQueueKey,
    },
}
impl DataQueueSelector<'_> {
    #[cfg(feature = "client")]
    pub(crate) const fn is_keyed(self) -> bool {
        matches!(self, Self::Keyed { .. })
    }
}

/// The host wait and the socket's absolute operation deadline are separate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataQueueWait(i32);
impl DataQueueWait {
    pub const IMMEDIATE: Self = Self(0);
    pub const HOST_UNTIL_ENTRY: Self = Self(-1);

    /// Host seconds must fit in the positive part of the signed field.
    pub fn seconds(seconds: u32) -> Result<Self, Error> {
        let seconds = i32::try_from(seconds)
            .ok()
            .filter(|seconds| *seconds > 0)
            .ok_or(Error::new(ErrorKind::InvalidLimit))?;
        Ok(Self(seconds))
    }

    #[cfg(feature = "client")]
    pub(crate) const fn wire_value(self) -> i32 {
        self.0
    }
}

/// A successful read supplies opaque data and, when present, key and sender information.
pub struct DataQueueEntry {
    pub(crate) body: SecretBytes,
    pub(crate) key: Option<DataQueueKey>,
    pub(crate) sender: Option<Zeroizing<[u8; 36]>>,
}
impl DataQueueEntry {
    pub fn expose_body(&self) -> &[u8] {
        self.body.expose()
    }

    pub fn expose_key(&self) -> Option<&[u8]> {
        self.key.as_ref().map(DataQueueKey::expose)
    }

    /// Borrow the full fixed-width sender field in the selected system CCSID.
    pub fn expose_sender(&self) -> Option<&[u8; 36]> {
        self.sender.as_deref()
    }
}
impl fmt::Debug for DataQueueEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DataQueueEntry { redacted }")
    }
}

/// The host's empty status differs from a present entry with a zero-byte body.
#[derive(Debug)]
pub enum DataQueueRead {
    Empty,
    Entry(DataQueueEntry),
}
