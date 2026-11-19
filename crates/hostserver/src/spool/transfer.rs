//! Spool metadata is independent of the negotiated Print character set and the transport budget.
use crate::{
    error::{Error, ErrorKind as E},
    secret::SecretBytes,
};

pub(crate) const MAX_BODY: usize = 16 * 1024 * 1024;
pub(crate) const MAX_CHUNK: usize = 32 * 1024;
const MAX_READS: usize = 4096;
const MAX_WORK: usize = 32 * 1024 * 1024;

/// Each ceiling has a separate resource owner. The advertised spool byte count raises none of them.
#[derive(Clone, Copy, Debug)]
pub struct SpoolReadOptions {
    bytes: usize,
    chunk: usize,
    requests: usize,
    wire_bytes: usize,
}
impl Default for SpoolReadOptions {
    fn default() -> Self {
        Self {
            bytes: MAX_BODY,
            chunk: MAX_CHUNK,
            requests: MAX_READS,
            wire_bytes: MAX_WORK,
        }
    }
}
impl SpoolReadOptions {
    /// Set lower independent body, chunk and read-request ceilings.
    pub fn new(bytes: usize, chunk: usize, requests: usize) -> Result<Self, Error> {
        if !(1..=MAX_BODY).contains(&bytes)
            || !(1..=MAX_CHUNK).contains(&chunk)
            || !(1..=MAX_READS).contains(&requests)
        {
            return Err(Error::new(E::InvalidLimit));
        }
        Ok(Self {
            bytes,
            chunk,
            requests,
            ..Self::default()
        })
    }

    /// Lower the aggregate work ceiling for the open, attributes and read path.
    pub fn with_wire_bytes(mut self, max_bytes: usize) -> Result<Self, Error> {
        if !(1..=MAX_WORK).contains(&max_bytes) {
            return Err(Error::new(E::InvalidLimit));
        }
        self.wire_bytes = max_bytes;
        Ok(self)
    }

    pub const fn bytes(self) -> usize {
        self.bytes
    }

    pub const fn chunk(self) -> usize {
        self.chunk
    }

    pub const fn requests(self) -> usize {
        self.requests
    }

    pub const fn wire_bytes(self) -> usize {
        self.wire_bytes
    }
}

#[derive(Debug)]
pub(crate) struct RawSpoolAttribute {
    pub(crate) id: u16,
    pub(crate) kind: u16,
    pub(crate) data: SecretBytes,
}

impl RawSpoolAttribute {
    pub(crate) fn find(attributes: &[Self], id: u16) -> Option<(u16, &[u8])> {
        attributes
            .iter()
            .find(|attribute| attribute.id == id)
            .map(|attribute| (attribute.kind, attribute.data.expose()))
    }
}

/// Optional values present in the NetPrint attribute reply.
#[derive(Debug)]
pub struct SpoolAttributes {
    pub(crate) format: Option<SecretBytes>,
    pub(crate) available_bytes: Option<u32>,
    pub(crate) job_ccsid: Option<u32>,
    pub(crate) unknown: Vec<RawSpoolAttribute>,
}
impl SpoolAttributes {
    /// Borrow the host's print-device format, including formats the SCS decoder does not interpret.
    pub fn format(&self) -> Option<&str> {
        self.format.as_ref().map(|value| {
            std::str::from_utf8(value.expose())
                .expect("strict UTF-8 output")
                .trim_matches(' ')
        })
    }

    /// The available-size attribute is metadata. RC19 establishes end of transfer.
    pub const fn available_bytes(&self) -> Option<u32> {
        self.available_bytes
    }

    /// Borrow the wire type and uninterpreted value of an extra validated attribute.
    pub fn expose_unknown_attribute(&self, id: u16) -> Option<(u16, &[u8])> {
        RawSpoolAttribute::find(&self.unknown, id)
    }

    pub const fn job_ccsid(&self) -> Option<u32> {
        self.job_ccsid
    }
}

/// Decode admission and SCS errors stay separate from NetPrint transport outcomes.
#[derive(Debug)]
pub enum SpoolDecodeError {
    TransferIncomplete,
    FormatUnavailable,
    UnsupportedFormat,
    CcsidUnavailable,
    Decoder(ts5250_scs::model::ScsError),
}
