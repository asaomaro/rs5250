//! Names and labels have different sentinel rules; neither silently defaults unknown CCSIDs.
use super::*;
use crate::database::cell::RawBackingKind;
use ts5250_ebcdic::strict::{StrictCodec, StrictError};

#[derive(Clone, Copy)]
pub(super) enum Encoding {
    Name(i16),
    Label(i16),
    Server,
    Opaque,
}
/// Borrowed metadata text retains its declared encoding and its complete originating record.
pub struct MetadataTextRef<'a> {
    record: &'a [u8],
    bytes: Option<&'a [u8]>,
    code_point: Option<u16>,
    encoding: Encoding,
    server_ccsid: u16,
    backing: RawBackingKind,
}
impl<'a> MetadataTextRef<'a> {
    /// None identifies a fixed Original/Extended name rather than a nested LLCP.
    pub const fn code_point(&self) -> Option<u16> {
        self.code_point
    }
    /// Borrow the exact bounded fixed-name or nested record, including unknown bytes.
    pub fn raw(&self) -> &'a [u8] {
        self.record
    }
    /// Unknown nested records have no invented text region.
    pub fn text_raw(&self) -> Option<&'a [u8]> {
        self.bytes
    }
    /// Name/label CCSIDs are signed16 on wire, unlike scalar CCSIDs.
    pub const fn declared_ccsid(&self) -> Option<i16> {
        match self.encoding {
            Encoding::Name(value) | Encoding::Label(value) => Some(value),
            _ => None,
        }
    }
    /// Resolve only the aliases confirmed for this name/label context.
    pub const fn conversion_ccsid(&self) -> Option<u16> {
        match self.encoding {
            Encoding::Name(-1..=1) | Encoding::Label(-1) | Encoding::Server => {
                Some(self.server_ccsid)
            }
            Encoding::Name(value) | Encoding::Label(value) => Some(value as u16),
            Encoding::Opaque => None,
        }
    }
    /// Strict conversion is explicit and allocation free; raw text is retained on unsupported encodings.
    pub fn decoded_len(&self, work: &mut OperationWork<'_>) -> Result<usize> {
        let bytes = self.bytes.ok_or(Kind::UnsupportedType)?;
        work.limits()
            .check(physical_resource(self.backing), bytes.len())?;
        charge(work, bytes.len())?;
        self.codec()?.decoded_len(bytes).map_err(error)
    }
    /// Validate all text and remaining work before changing caller storage.
    pub fn decode_into(&self, out: &mut [u8], work: &mut OperationWork<'_>) -> Result<usize> {
        let length = self.decoded_len(work)?;
        if out.len() < length {
            return Err(Kind::OutputTooSmall.into());
        }
        let bytes = self.bytes.ok_or(Kind::UnsupportedType)?;
        charge(
            work,
            bytes
                .len()
                .checked_mul(2)
                .and_then(|n| n.checked_add(length))
                .ok_or(Kind::Overflow)?,
        )?;
        self.codec()?.decode_into(bytes, out).map_err(error)
    }
    /// Label0/1 have no confirmed alias; reject them even if a general codec accepts such an ID.
    fn codec(&self) -> Result<StrictCodec> {
        if matches!(self.encoding, Encoding::Label(0 | 1)) {
            return Err(Kind::UnsupportedCcsid.into());
        }
        StrictCodec::new(u32::from(
            self.conversion_ccsid().ok_or(Kind::UnsupportedType)?,
        ))
        .map_err(error)
    }
}
/// Bind validated relative indexes to their one charged owner without copying any string.
pub(super) fn view<'a>(
    raw: &'a [u8],
    index: &TextIndex,
    server_ccsid: u16,
    backing: RawBackingKind,
) -> MetadataTextRef<'a> {
    MetadataTextRef {
        record: &raw[index.raw.clone()],
        bytes: index.text.as_ref().map(|range| &raw[range.clone()]),
        code_point: index.code_point,
        encoding: index.encoding,
        server_ccsid,
        backing,
    }
}
/// Translate closed codec errors without retaining any rejected text.
fn error(error: StrictError) -> super::super::error::DatabaseError {
    match error {
        StrictError::Unsupported => Kind::UnsupportedCcsid,
        StrictError::Overflow => Kind::Overflow,
        StrictError::OutputTooSmall => Kind::OutputTooSmall,
        StrictError::InvalidText | StrictError::Unmappable => Kind::InvalidValue,
    }
    .into()
}
redacted!(MetadataTextRef<'_>);
