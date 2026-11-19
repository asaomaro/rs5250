//! File-read budgets are local and independent of the remote block or size attributes.
use crate::error::{Error, ErrorKind as E};

pub(crate) const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const MAX_CHUNK_BYTES: usize = 32 * 1024;
pub(crate) const MAX_FILE_REQUESTS: usize = 4096;
pub(crate) const MAX_FILE_WIRE: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IfsReadOptions {
    pub(crate) offset: u64,
    pub(crate) length: Option<usize>,
    pub(crate) body_bytes: usize,
    pub(crate) chunk_bytes: usize,
    pub(crate) requests: usize,
    pub(crate) wire_bytes: usize,
}
impl Default for IfsReadOptions {
    fn default() -> Self {
        Self {
            offset: 0,
            length: None,
            body_bytes: MAX_BODY_BYTES,
            chunk_bytes: MAX_CHUNK_BYTES,
            requests: MAX_FILE_REQUESTS,
            wire_bytes: MAX_FILE_WIRE,
        }
    }
}
impl IfsReadOptions {
    /// Read until a remote EOF or a local ceiling, starting at the given byte offset.
    pub fn from_offset(offset: u64) -> Result<Self, Error> {
        if offset > i64::MAX as u64 {
            return Err(Error::new(E::InvalidField));
        }
        Ok(Self {
            offset,
            ..Self::default()
        })
    }

    /// Request a positive bounded range. Its completion does not imply EOF.
    pub fn range(offset: u64, length: usize) -> Result<Self, Error> {
        if !(1..=MAX_BODY_BYTES).contains(&length)
            || offset
                .checked_add(length as u64)
                .is_none_or(|end| end > i64::MAX as u64)
        {
            return Err(Error::new(E::InvalidLimit));
        }
        Ok(Self {
            offset,
            length: Some(length),
            ..Self::default()
        })
    }

    /// Lower the independent body, chunk, request and cumulative wire ceilings.
    pub fn with_limits(
        mut self,
        body_bytes: usize,
        chunk_bytes: usize,
        requests: usize,
        wire_bytes: usize,
    ) -> Result<Self, Error> {
        if !(1..=MAX_BODY_BYTES).contains(&body_bytes)
            || !(1..=MAX_CHUNK_BYTES).contains(&chunk_bytes)
            || !(1..=MAX_FILE_REQUESTS).contains(&requests)
            || !(1..=MAX_FILE_WIRE).contains(&wire_bytes)
            || self.length.is_some_and(|length| length > body_bytes)
        {
            return Err(Error::new(E::InvalidLimit));
        }
        self.body_bytes = body_bytes;
        self.chunk_bytes = chunk_bytes;
        self.requests = requests;
        self.wire_bytes = wire_bytes;
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfsReadLimit {
    BodyBytes,
    Requests,
    Offset,
}

/// An OPEN size is an independent metadata value from the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IfsOpenAttributes {
    pub size_bytes: u64,
}
