//! Data Queue names and service metadata do not depend on a socket.
use crate::program::names::ObjectName;
use std::fmt;

#[cfg(feature = "client")]
pub(crate) mod wire;

mod attributes;
mod entry;
mod mutation;
pub use attributes::{DataQueueAttributes, DataQueueOrder, DataQueueRefusal};
#[cfg(feature = "client")]
pub(crate) use attributes::{MAX_ENTRY_BYTES, MAX_KEY_BYTES};
pub use entry::{
    DataQueueEntry, DataQueueKey, DataQueueRead, DataQueueSearch, DataQueueSelector, DataQueueWait,
};

pub use mutation::{DataQueueAuthority, DataQueueCreateOptions};

/// A queue selected by an exact library and object name.
pub struct DataQueueName {
    library: ObjectName,
    queue: ObjectName,
}
impl DataQueueName {
    /// Keep the caller's validated components and their order.
    pub fn new(library: ObjectName, queue: ObjectName) -> Self {
        Self { library, queue }
    }

    pub const fn library(&self) -> &ObjectName {
        &self.library
    }

    pub const fn queue(&self) -> &ObjectName {
        &self.queue
    }
}
impl fmt::Debug for DataQueueName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DataQueueName { redacted }")
    }
}

/// Version, release and modification reported by the Data Queue service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataQueueRelease {
    pub version: u8,
    pub release: u8,
    pub modification: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_name_retains_exact_components_without_formatting_them() {
        let name = DataQueueName::new(
            ObjectName::new("LIB$PRIV").unwrap(),
            ObjectName::new("EXACT#NAME").unwrap(),
        );
        assert_eq!(name.library().expose(), "LIB$PRIV");
        assert_eq!(name.queue().expose(), "EXACT#NAME");
        assert_eq!(format!("{name:?}"), "DataQueueName { redacted }");
    }
}
