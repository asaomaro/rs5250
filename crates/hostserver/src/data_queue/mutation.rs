//! Data Queue creation values express authority and storage settings explicitly.
use super::{
    DataQueueOrder,
    attributes::{MAX_ENTRY_BYTES, MAX_KEY_BYTES},
};
use crate::error::{Error, ErrorKind};
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DataQueueAuthority {
    All,
    Change,
    Exclude,
    Use,
    #[default]
    LibraryCreateAuthority,
}

/// Validated dimensions for a new queue. The description is encoded in the connection CCSID.
#[derive(Clone, Copy)]
pub struct DataQueueCreateOptions<'a> {
    pub(crate) maximum_entry_bytes: u32,
    pub(crate) order: DataQueueOrder,
    pub(crate) authority: DataQueueAuthority,
    pub(crate) saves_sender: bool,
    pub(crate) forces_storage: bool,
    pub(crate) description: &'a str,
}

impl<'a> DataQueueCreateOptions<'a> {
    pub fn new(maximum_entry_bytes: u32, order: DataQueueOrder) -> Result<Self, Error> {
        if !(1..=MAX_ENTRY_BYTES as u32).contains(&maximum_entry_bytes)
            || matches!(order, DataQueueOrder::Keyed { key_bytes }
                if !(1..=MAX_KEY_BYTES as u16).contains(&key_bytes))
        {
            return Err(Error::new(ErrorKind::InvalidLength));
        }
        Ok(Self {
            maximum_entry_bytes,
            order,
            authority: DataQueueAuthority::default(),
            saves_sender: false,
            forces_storage: false,
            description: "",
        })
    }

    pub const fn with_authority(mut self, authority: DataQueueAuthority) -> Self {
        self.authority = authority;
        self
    }

    pub const fn with_sender_information(mut self, enabled: bool) -> Self {
        self.saves_sender = enabled;
        self
    }

    pub const fn with_forced_storage(mut self, enabled: bool) -> Self {
        self.forces_storage = enabled;
        self
    }

    pub const fn with_description(mut self, description: &'a str) -> Self {
        self.description = description;
        self
    }
}

impl fmt::Debug for DataQueueCreateOptions<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DataQueueCreateOptions")
            .field("maximum_entry_bytes", &self.maximum_entry_bytes)
            .field("order", &self.order)
            .field("authority", &self.authority)
            .field("saves_sender", &self.saves_sender)
            .field("forces_storage", &self.forces_storage)
            .finish_non_exhaustive()
    }
}
