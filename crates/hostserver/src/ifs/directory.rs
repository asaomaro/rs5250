//! Directory rows own their names independently of the short-lived receive frame.
use crate::{
    error::{Error, ErrorKind as E},
    secret::SecretBytes,
};

pub(crate) const MAX_PAGE_ROWS: u16 = 63;
pub(crate) const MAX_PAGES: u8 = 16;
pub(crate) const MAX_DIRECTORY_WIRE: usize = 8 * 1024 * 1024;

/// The host's object type. Unknown values are retained for later interpretation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfsObjectKind {
    File,
    Directory,
    SymbolicLink,
    SystemObject,
    Fifo,
    CharacterDevice,
    BlockDevice,
    Socket,
    Unknown(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IfsTimestamp {
    /// Signed Unix time from the GMT-based File exchange.
    pub seconds: i32,
    pub microseconds: u32,
}

/// One row admitted by the matching list terminal. The name is redacted in Debug.
#[derive(Debug)]
pub struct IfsEntry {
    pub(crate) name: SecretBytes,
    pub kind: IfsObjectKind,
    pub size_bytes: u64,
    pub attributes: u32,
    pub created: IfsTimestamp,
    pub modified: IfsTimestamp,
    pub accessed: IfsTimestamp,
    pub filesystem_type: Option<u16>,
    pub symbolic_link: Option<bool>,
}
impl IfsEntry {
    /// Borrow the received name with the host's original case.
    pub fn name(&self) -> &str {
        std::str::from_utf8(self.name.expose()).expect("strictly decoded File name")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfsNotFound {
    Entry,
    ParentPath,
}

#[derive(Debug)]
pub enum IfsStat {
    Present(IfsEntry),
    Missing(IfsNotFound),
}

/// The terminal belongs to this page, and any continuation stays inside its cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IfsPageEnd {
    More,
    Complete,
    Missing(IfsNotFound),
    PageLimit,
}

#[derive(Debug)]
pub struct IfsDirectoryPage {
    pub entries: Vec<IfsEntry>,
    pub end: IfsPageEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IfsListOptions {
    rows: u16,
    pages: u8,
    wire_bytes: usize,
}
impl Default for IfsListOptions {
    fn default() -> Self {
        Self {
            rows: MAX_PAGE_ROWS,
            pages: MAX_PAGES,
            wire_bytes: MAX_DIRECTORY_WIRE,
        }
    }
}
impl IfsListOptions {
    /// Reserve one receive frame for the terminal in addition to the requested rows (IFS D2).
    pub fn new(rows: u16, pages: u8, wire_bytes: usize) -> Result<Self, Error> {
        if !(1..=MAX_PAGE_ROWS).contains(&rows)
            || !(1..=MAX_PAGES).contains(&pages)
            || !(1..=MAX_DIRECTORY_WIRE).contains(&wire_bytes)
        {
            return Err(Error::new(E::InvalidLimit));
        }
        Ok(Self {
            rows,
            pages,
            wire_bytes,
        })
    }

    pub const fn rows(self) -> u16 {
        self.rows
    }
    pub const fn pages(self) -> u8 {
        self.pages
    }
    pub const fn wire_bytes(self) -> usize {
        self.wire_bytes
    }
}
