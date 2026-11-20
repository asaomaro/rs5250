//! DDM's DSS and LL/CP boundaries are independent of the 20-byte host service frame.
//! Facts: ACS DDMDataStream::{construct,write} and DDMObjectDataStream (DDM F2).
use crate::error::{Error, ErrorKind as E};
use std::fmt;

#[cfg(feature = "client")]
pub(crate) mod auth;
#[cfg(feature = "client")]
pub(crate) mod member;
#[cfg(feature = "client")]
pub(crate) mod write;

#[cfg(feature = "client")]
use crate::{limits::WireLimits, secret::SecretBytes};
#[cfg(feature = "client")]
use zeroize::Zeroizing;

pub const DSS_HEADER_BYTES: usize = 6;
pub const DSS_SEGMENT_BYTES: usize = 32_767;
pub const DSS_MAX_LOGICAL_BYTES: usize = 1024 * 1024;
const DSS_MAX_REPLY_BYTES: usize = 4 * 1024 * 1024;
const DSS_MAX_SEGMENTS: usize = 64;
const DSS_MAX_REPLY_FRAMES: usize = 16;
const DSS_ID: u8 = 0xd0;
const CHAIN: u8 = 0x40;
const SAME_CORRELATION: u8 = 0x10;

type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DssKind {
    Request = 1,
    Reply = 2,
    Object = 3,
}

/// One physical segment. The first segment has the full header; continuations have two length bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DssSegment {
    wire_bytes: usize,
    header_bytes: usize,
    continued: bool,
}
impl DssSegment {
    pub const fn wire_bytes(self) -> usize {
        self.wire_bytes
    }

    pub const fn body_bytes(self) -> usize {
        self.wire_bytes - self.header_bytes
    }

    pub const fn continued(self) -> bool {
        self.continued
    }

    /// Read only a continuation prefix, independently of any enclosing DSS type or correlation.
    pub fn continuation(bytes: [u8; 2]) -> Result<Self> {
        let raw = u16::from_be_bytes(bytes);
        let continued = raw == u16::MAX;
        let wire_bytes = if continued {
            DSS_SEGMENT_BYTES
        } else {
            usize::from(raw)
        };
        if !(2..=DSS_SEGMENT_BYTES).contains(&wire_bytes) {
            return Err(Error::new(E::InvalidLength));
        }
        Ok(Self {
            wire_bytes,
            header_bytes: 2,
            continued,
        })
    }
}

/// Validated metadata from the first segment only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DssHeader {
    segment: DssSegment,
    kind: DssKind,
    flags: u8,
    correlation: u16,
}
impl DssHeader {
    pub fn parse(bytes: [u8; DSS_HEADER_BYTES]) -> Result<Self> {
        if bytes[2] != DSS_ID || bytes[3] & !0x73 != 0 {
            return Err(Error::new(E::InvalidHeader));
        }
        let flags = bytes[3] & 0x70;
        let kind = match bytes[3] & 3 {
            1 => DssKind::Request,
            2 => DssKind::Reply,
            3 => DssKind::Object,
            _ => return Err(Error::new(E::InvalidHeader)),
        };
        let raw = u16::from_be_bytes([bytes[0], bytes[1]]);
        let wire_bytes = usize::from(raw & 0x7fff);
        if wire_bytes < DSS_HEADER_BYTES {
            return Err(Error::new(E::InvalidLength));
        }
        Ok(Self {
            segment: DssSegment {
                wire_bytes,
                header_bytes: DSS_HEADER_BYTES,
                continued: raw & 0x8000 != 0,
            },
            kind,
            flags,
            correlation: u16::from_be_bytes([bytes[4], bytes[5]]),
        })
    }

    /// Encode one physical DSS; a chained request can carry a second same-correlation object.
    pub fn encode(
        kind: DssKind,
        correlation: u16,
        body_bytes: usize,
        same_correlation_next: bool,
    ) -> Result<[u8; DSS_HEADER_BYTES]> {
        let size = body_bytes
            .checked_add(DSS_HEADER_BYTES)
            .filter(|length| *length <= DSS_SEGMENT_BYTES)
            .ok_or(Error::new(E::FrameLimit))? as u16;
        if correlation > 0x7fff {
            return Err(Error::new(E::InvalidField));
        }
        let chain = if same_correlation_next {
            CHAIN | SAME_CORRELATION
        } else {
            0
        };
        let [hi, lo] = size.to_be_bytes();
        let [corr_hi, corr_lo] = correlation.to_be_bytes();
        Ok([hi, lo, DSS_ID, chain | kind as u8, corr_hi, corr_lo])
    }

    pub const fn segment(self) -> DssSegment {
        self.segment
    }

    pub const fn kind(self) -> DssKind {
        self.kind
    }

    pub const fn correlation(self) -> u16 {
        self.correlation
    }

    pub const fn is_chained(self) -> bool {
        self.flags & CHAIN != 0
    }

    pub const fn has_same_correlation(self) -> bool {
        self.flags & SAME_CORRELATION != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DssBoundary {
    Header,
    Continuation,
    Complete,
}

/// Remaining per-operation receive capacity, shared by correlated exchanges.
#[derive(Clone, Copy)]
pub(crate) struct DssReplyAllowance {
    wire_bytes: usize,
    frames: usize,
    segments: usize,
}

impl Default for DssReplyAllowance {
    fn default() -> Self {
        Self {
            wire_bytes: DSS_MAX_REPLY_BYTES,
            frames: DSS_MAX_REPLY_FRAMES,
            segments: DSS_MAX_SEGMENTS,
        }
    }
}

impl DssReplyAllowance {
    #[cfg(feature = "client")]
    pub(crate) fn check_next_reply(self) -> Result<()> {
        if self.wire_bytes < DSS_HEADER_BYTES + 4 || self.frames == 0 || self.segments == 0 {
            return Err(Error::new(E::FrameLimit));
        }
        Ok(())
    }
}

/// A single correlated reply's structural budget. Admit a prefix before any carrier reads its body.
pub struct DssReplyBudget {
    correlation: u16,
    logical_limit: usize,
    allowance: DssReplyAllowance,
    logical_bytes: usize,
    wire_bytes: usize,
    frames: usize,
    segments: usize,
    next: DssBoundary,
    chained: bool,
}

impl DssReplyBudget {
    pub fn new(correlation: u16, logical_limit: usize) -> Result<Self> {
        if correlation > 0x7fff
            || !(DSS_HEADER_BYTES..=DSS_MAX_LOGICAL_BYTES).contains(&logical_limit)
        {
            return Err(Error::new(E::InvalidLimit));
        }
        Ok(Self {
            correlation,
            logical_limit,
            allowance: DssReplyAllowance::default(),
            logical_bytes: 0,
            wire_bytes: 0,
            frames: 0,
            segments: 0,
            next: DssBoundary::Header,
            chained: false,
        })
    }

    #[cfg(feature = "client")]
    pub(crate) fn with_allowance(mut self, allowance: DssReplyAllowance) -> Self {
        self.allowance = allowance;
        self
    }

    #[cfg(feature = "client")]
    pub(crate) fn admit_prefix(&self, prefix_bytes: usize) -> Result<()> {
        if prefix_bytes > self.allowance.wire_bytes - self.wire_bytes
            || self.segments == self.allowance.segments
            || (self.next == DssBoundary::Header && self.frames == self.allowance.frames)
        {
            return Err(Error::new(E::FrameLimit));
        }
        Ok(())
    }

    #[cfg(feature = "client")]
    pub(crate) fn remaining(&self) -> DssReplyAllowance {
        DssReplyAllowance {
            wire_bytes: self.allowance.wire_bytes - self.wire_bytes,
            frames: self.allowance.frames - self.frames,
            segments: self.allowance.segments - self.segments,
        }
    }

    pub const fn next(&self) -> DssBoundary {
        self.next
    }

    /// Accept only a reply or object for the current request, before its first segment's body.
    /// ACS correlates every reply by its header ID, including after another chained DSS (DDM F2).
    pub fn admit_header(&mut self, header: DssHeader) -> Result<DssSegment> {
        if self.next != DssBoundary::Header
            || header.correlation() != self.correlation
            || header.kind() == DssKind::Request
        {
            return Err(Error::new(E::UnexpectedReply));
        }
        if self.frames == self.allowance.frames {
            return Err(Error::new(E::FrameLimit));
        }
        let segment = header.segment();
        self.admit_segment(segment, segment.wire_bytes(), header.is_chained())?;
        self.frames += 1;
        self.chained = header.is_chained();
        Ok(segment)
    }

    /// Admit the continuation of the previous header's logical DSS without changing its correlation.
    pub fn admit_continuation(&mut self, bytes: [u8; 2]) -> Result<DssSegment> {
        if self.next != DssBoundary::Continuation {
            return Err(Error::new(E::UnexpectedReply));
        }
        let segment = DssSegment::continuation(bytes)?;
        let logical = self.logical_bytes + segment.body_bytes();
        self.admit_segment(segment, logical, self.chained)?;
        Ok(segment)
    }

    fn admit_segment(&mut self, segment: DssSegment, logical: usize, chained: bool) -> Result<()> {
        if logical > self.logical_limit
            || self.wire_bytes + segment.wire_bytes() > self.allowance.wire_bytes
            || self.segments == self.allowance.segments
        {
            return Err(Error::new(E::FrameLimit));
        }
        self.wire_bytes += segment.wire_bytes();
        self.logical_bytes = logical;
        self.segments += 1;
        self.next = if segment.continued() {
            DssBoundary::Continuation
        } else if chained {
            DssBoundary::Header
        } else {
            DssBoundary::Complete
        };
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct DdmObject<'a> {
    code_point: u16,
    bytes: &'a [u8],
}

impl<'a> DdmObject<'a> {
    pub const fn code_point(self) -> u16 {
        self.code_point
    }

    /// Borrow potentially sensitive contents from an already checked LL/CP region.
    pub const fn expose_data(self) -> &'a [u8] {
        self.bytes
    }
}

impl fmt::Debug for DdmObject<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DdmObject")
            .field("code_point", &self.code_point)
            .field("data_bytes", &self.bytes.len())
            .finish()
    }
}

/// An exact and fully checked sequence of sibling DDM objects or nested parameters.
pub struct DdmObjects<'a> {
    unread: &'a [u8],
    count: usize,
}

impl<'a> DdmObjects<'a> {
    pub fn parse(body: &'a [u8], maximum: usize) -> Result<Self> {
        if body.len() > DSS_MAX_LOGICAL_BYTES {
            return Err(Error::new(E::FrameLimit));
        }
        let mut rest = body;
        let mut count = 0;
        while !rest.is_empty() {
            if count == maximum {
                return Err(Error::new(E::ParameterLimit));
            }
            let (_, consumed) = object(rest)?;
            rest = &rest[consumed..];
            count += 1;
        }
        Ok(Self {
            unread: body,
            count,
        })
    }
}

impl<'a> Iterator for DdmObjects<'a> {
    type Item = DdmObject<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.unread.is_empty() {
            return None;
        }
        let (value, used) = object(self.unread).expect("immutable checked LL/CP sequence");
        self.unread = &self.unread[used..];
        self.count -= 1;
        Some(value)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.count, Some(self.count))
    }
}

impl ExactSizeIterator for DdmObjects<'_> {}
impl std::iter::FusedIterator for DdmObjects<'_> {}

fn object(bytes: &[u8]) -> Result<(DdmObject<'_>, usize)> {
    let [l0, l1, c0, c1] = *bytes.first_chunk::<4>().ok_or(Error::new(E::Truncated))?;
    let length = u16::from_be_bytes([l0, l1]);
    let code_point = u16::from_be_bytes([c0, c1]);
    let (header, end) = if length == 0x8008 && code_point == 0xd405 {
        // ACS S38BUF expresses the body size separately for a large logical object (DDM F2).
        let [_, _, _, _, b0, b1, b2, b3] =
            *bytes.first_chunk::<8>().ok_or(Error::new(E::Truncated))?;
        let body = usize::try_from(u32::from_be_bytes([b0, b1, b2, b3]))
            .map_err(|_| Error::new(E::InvalidLength))?;
        if !(32_764..=DSS_MAX_LOGICAL_BYTES - 8).contains(&body) {
            return Err(Error::new(E::InvalidLength));
        }
        (8, 8 + body)
    } else if (4..=0x7fff).contains(&length) {
        (4, usize::from(length))
    } else {
        return Err(Error::new(E::InvalidLength));
    };
    let bytes = bytes.get(header..end).ok_or(Error::new(E::Truncated))?;
    Ok((DdmObject { code_point, bytes }, end))
}

#[cfg(feature = "client")]
fn allocate(length: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|_| Error::new(E::AllocationFailed))?;
    Ok(bytes)
}

#[cfg(feature = "client")]
fn encode_request(
    correlation: u16,
    chained: bool,
    code_point: u16,
    fields: &[(u16, &[u8])],
    limits: WireLimits,
) -> Result<SecretBytes> {
    let mut length = 4_usize;
    if fields.len() > usize::from(limits.max_parameters()) {
        return Err(Error::new(E::ParameterLimit));
    }
    for (_, bytes) in fields {
        length = length
            .checked_add(4)
            .and_then(|remaining| remaining.checked_add(bytes.len()))
            .ok_or(Error::new(E::FrameLimit))?;
    }
    let header = DssHeader::encode(DssKind::Request, correlation, length, chained)?;
    let total = DSS_HEADER_BYTES + length;
    if total > limits.max_frame_bytes() {
        return Err(Error::new(E::FrameLimit));
    }
    let mut frame = Zeroizing::new(allocate(total)?);
    frame.extend(header);
    frame.extend((length as u16).to_be_bytes());
    frame.extend(code_point.to_be_bytes());
    for (parameter, data) in fields {
        frame.extend(((data.len() + 4) as u16).to_be_bytes());
        frame.extend(parameter.to_be_bytes());
        frame.extend_from_slice(data);
    }
    Ok(SecretBytes::new(std::mem::take(&mut *frame)))
}

#[cfg(test)]
mod tests;
