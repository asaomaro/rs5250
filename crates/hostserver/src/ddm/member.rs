//! DDM file identities use exact components and an explicit sequential write block size.
use crate::program::names::ObjectName;
use std::{fmt, num::NonZeroU16};

pub struct DdmMemberName {
    library: ObjectName,
    file: ObjectName,
    member: ObjectName,
}

impl DdmMemberName {
    pub fn new(library: ObjectName, file: ObjectName, member: ObjectName) -> Self {
        Self {
            library,
            file,
            member,
        }
    }

    pub const fn library(&self) -> &ObjectName {
        &self.library
    }

    pub const fn file(&self) -> &ObjectName {
        &self.file
    }

    pub const fn member(&self) -> &ObjectName {
        &self.member
    }
}

impl fmt::Debug for DdmMemberName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DdmMemberName { redacted }")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DdmOpenOptions {
    blocking_factor: NonZeroU16,
}

impl DdmOpenOptions {
    pub const fn with_blocking_factor(mut self, factor: NonZeroU16) -> Self {
        self.blocking_factor = factor;
        self
    }

    pub const fn blocking_factor(self) -> u16 {
        self.blocking_factor.get()
    }
}

impl Default for DdmOpenOptions {
    fn default() -> Self {
        Self {
            blocking_factor: NonZeroU16::new(100).expect("nonzero blocking factor"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DdmMemberMetadata {
    pub(crate) record_bytes: u16,
    pub(crate) stride_bytes: u16,
    pub(crate) null_map_offset: u16,
    pub(crate) block_count: u16,
    pub(crate) content_ccsid: u16,
}

impl DdmMemberMetadata {
    pub const fn record_bytes(self) -> u16 {
        self.record_bytes
    }

    pub const fn stride_bytes(self) -> u16 {
        self.stride_bytes
    }

    pub const fn null_map_offset(self) -> u16 {
        self.null_map_offset
    }

    pub const fn block_count(self) -> u16 {
        self.block_count
    }

    pub const fn content_ccsid(self) -> u16 {
        self.content_ccsid
    }
}
