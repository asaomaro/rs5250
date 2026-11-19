//! Attribute and refusal values do not borrow the receive buffer.
use std::fmt;
use zeroize::Zeroizing;

#[cfg(feature = "client")]
pub(crate) const MAX_ENTRY_BYTES: usize = 64_512;
#[cfg(feature = "client")]
pub(crate) const MAX_KEY_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataQueueOrder {
    Fifo,
    Lifo,
    Keyed { key_bytes: u16 },
}

/// Metadata is a snapshot. The host remains the authority for subsequent operations.
pub struct DataQueueAttributes {
    pub(crate) order: DataQueueOrder,
    pub(crate) maximum_entry_bytes: u32,
    pub(crate) saves_sender: bool,
    pub(crate) forces_storage: bool,
    pub(crate) description: Zeroizing<[u8; 50]>,
}
impl DataQueueAttributes {
    pub const fn order(&self) -> DataQueueOrder {
        self.order
    }

    pub const fn maximum_entry_bytes(&self) -> u32 {
        self.maximum_entry_bytes
    }

    pub const fn saves_sender(&self) -> bool {
        self.saves_sender
    }

    pub const fn forces_storage(&self) -> bool {
        self.forces_storage
    }

    /// Borrow the server's complete fixed-width description in the system CCSID.
    pub fn expose_description(&self) -> &[u8; 50] {
        &self.description
    }
}
impl fmt::Debug for DataQueueAttributes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DataQueueAttributes")
            .field("order", &self.order)
            .field("maximum_entry_bytes", &self.maximum_entry_bytes)
            .field("saves_sender", &self.saves_sender)
            .field("forces_storage", &self.forces_storage)
            .finish_non_exhaustive()
    }
}

/// Known business failure classifications contain neither an object nor diagnostic text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataQueueRefusal {
    LibraryNotFound,
    QueueNotFound,
    Authority,
    AlreadyExists,
    QueueTypeMismatch,
    QueueDestroyed,
    UnsupportedLength,
    ExitRejected,
    ExitAuthority,
    ExitNotFound,
    InvalidExitNumber,
}
