//! Bounded QGY query types and wire formats. The client owns the list's conversation and lifetime.
use crate::program::{
    error::{ErrorKind as E, Result},
    names::ObjectName,
};

mod jobs;
pub use jobs::{JobEntry, JobFilter, JobInformation, JobNumber, JobQuery, JobStatus, JobType};
mod users;
#[cfg(feature = "client")]
pub(crate) mod wire;
pub use users::{Membership, ProfileKind, UserEntry, UserQuery, UserSelection};

/// Select a fixed object name, an IBM i trailing-star prefix, or every name in the selected scope.
#[derive(Debug)]
pub enum NameSelection {
    Exact(ObjectName),
    Prefix(ObjectName),
    All,
}

/// The object API accepts a named library or the explicit library-list selector.
#[derive(Debug)]
pub enum ObjectLibraries {
    Named(ObjectName),
    LibraryList,
}

/// The basic object format returns no additional keys.
#[derive(Debug)]
pub struct ObjectQuery {
    pub name: NameSelection,
    pub libraries: ObjectLibraries,
    /// An exact type without its wire prefix, or all object types.
    pub object_type: Option<ObjectName>,
}

/// Validated limits for a complete list query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListOptions {
    max_entries: usize,
    page_entries: usize,
}
impl ListOptions {
    /// Establish both ceilings before the client takes a connection.
    pub fn new(max_entries: usize, page_entries: usize) -> Result<Self> {
        if !(1..=4096).contains(&max_entries) || !(1..=128).contains(&page_entries) {
            return Err(E::InvalidLimit.into());
        }
        Ok(Self {
            max_entries,
            page_entries,
        })
    }

    pub const fn max_entries(self) -> usize {
        self.max_entries
    }

    pub const fn page_entries(self) -> usize {
        self.page_entries
    }
}
impl Default for ListOptions {
    fn default() -> Self {
        Self {
            max_entries: 200,
            page_entries: 128,
        }
    }
}

/// A QGYOLOBJ basic entry. The type omits the leading wire asterisk.
#[derive(Debug)]
pub struct ObjectEntry {
    pub name: ObjectName,
    pub library: ObjectName,
    pub object_type: ObjectName,
}
