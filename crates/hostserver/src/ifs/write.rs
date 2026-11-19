//! Write intent is fixed before the File service can create or replace an object (IFS D4).
use super::transfer::{MAX_BODY_BYTES, MAX_CHUNK_BYTES, MAX_FILE_REQUESTS, MAX_FILE_WIRE};
use crate::error::{Error, ErrorKind as E};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfsWriteMode {
    CreateNew,
    ReplaceExisting,
    UpdateExisting { offset: u64 },
}
impl IfsWriteMode {
    pub const fn offset(self) -> u64 {
        match self {
            Self::UpdateExisting { offset } => offset,
            Self::CreateNew | Self::ReplaceExisting => 0,
        }
    }
}

/// Independent body, chunk, request and wire ceilings for an explicit mutation.
#[derive(Clone, Copy, Debug)]
pub struct IfsWriteOptions {
    pub(crate) mode: IfsWriteMode,
    pub(crate) body_bytes: usize,
    pub(crate) chunk_bytes: usize,
    pub(crate) requests: usize,
    pub(crate) wire_bytes: usize,
    pub(crate) force_to_storage: bool,
}
impl IfsWriteOptions {
    pub const fn new(mode: IfsWriteMode) -> Self {
        Self {
            mode,
            body_bytes: MAX_BODY_BYTES,
            chunk_bytes: MAX_CHUNK_BYTES,
            requests: MAX_FILE_REQUESTS,
            wire_bytes: MAX_FILE_WIRE,
            force_to_storage: false,
        }
    }

    pub const fn mode(&self) -> IfsWriteMode {
        self.mode
    }

    /// Lower the maximum payload, one WRITE payload, request count and cumulative wire bytes.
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
        {
            return Err(Error::new(E::InvalidLimit));
        }
        self.body_bytes = body_bytes;
        self.chunk_bytes = chunk_bytes;
        self.requests = requests;
        self.wire_bytes = wire_bytes;
        Ok(self)
    }

    /// Set the protocol's storage flag while retaining the separate WRITE and CLOSE outcomes.
    pub const fn with_force_to_storage(mut self, enabled: bool) -> Self {
        self.force_to_storage = enabled;
        self
    }

    pub const fn force_to_storage(&self) -> bool {
        self.force_to_storage
    }

    pub fn limits(&self) -> (usize, usize, usize, usize) {
        (
            self.body_bytes,
            self.chunk_bytes,
            self.requests,
            self.wire_bytes,
        )
    }
}
