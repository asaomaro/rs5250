//! User and group conditions share QGY ownership without exposing host list positions or handles.
use super::NameSelection;
use crate::{program::names::ObjectName, secret::SecretBytes};

/// Membership can be limited to a particular group or to profiles without a group.
#[derive(Debug)]
pub enum Membership {
    Group(ObjectName),
    NoGroup,
}

/// Typed QGYOLAUS criteria keep the group argument tied to members selection.
#[derive(Debug)]
pub enum UserSelection {
    All,
    Users,
    Groups,
    Members(Membership),
}

/// Match profile names independently of the authorized-user selection.
#[derive(Debug)]
pub struct UserQuery {
    pub name: NameSelection,
    pub selection: UserSelection,
}

/// A profile's category as declared by the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileKind {
    User,
    Group,
}

/// One AUTU0250 row. The returned group order is preserved.
pub struct UserEntry {
    pub(crate) name: ObjectName,
    pub(crate) kind: ProfileKind,
    pub(crate) has_members: bool,
    pub(crate) description: SecretBytes,
    pub(crate) groups: Vec<ObjectName>,
}
impl UserEntry {
    /// Borrow the profile name explicitly.
    pub fn name(&self) -> &ObjectName {
        &self.name
    }

    pub const fn kind(&self) -> ProfileKind {
        self.kind
    }

    pub const fn has_members(&self) -> bool {
        self.has_members
    }

    /// Borrow the decoded description without including it in general formatting.
    pub fn description(&self) -> &str {
        std::str::from_utf8(self.description.expose()).expect("strict UTF-8 output")
    }

    pub fn groups(&self) -> &[ObjectName] {
        &self.groups
    }
}
impl std::fmt::Debug for UserEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserEntry")
            .field("kind", &self.kind)
            .field("has_members", &self.has_members)
            .field("group_count", &self.groups.len())
            .finish_non_exhaustive()
    }
}
