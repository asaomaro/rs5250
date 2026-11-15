//! Original anchor: packages/tn5250/src/protocol/gds.ts::parseRecord/buildRecord/buildNegativeResponse.
//! CLIENT_FLAG2/negative facts: ACS DS5250::sendAll/sendAid/tokenizeData; work research F8.
//! Flag2 remains caller policy; the former blanket-0x80 claim is withdrawn.
//! GDS byte layout and error precedence follow the saved protocol contract.
//! Extra header fields remain borrowed so future consumers need not reparse or lose them.
//! 20261115-native-display-datastream D14: one no-allocation core also serves strictly bounded display diagnostics.
use super::{
    bytes::{ByteWriter, protocol_error},
    constants::{GDS_TYPE, hdr_flag},
};
use crate::{Resource, WireError};
use std::fmt;

/// Five recognized header flags; ParsedRecord also preserves all received raw flag bits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecordHeaderFlags {
    pub err: bool,
    pub atn: bool,
    pub srq: bool,
    pub trq: bool,
    pub hlp: bool,
}
impl RecordHeaderFlags {
    /// Decode recognized flags without discarding unknown bits from the parsed record.
    fn from_byte(value: u8) -> Self {
        Self {
            err: value & hdr_flag::ERR != 0,
            atn: value & hdr_flag::ATN != 0,
            srq: value & hdr_flag::SRQ != 0,
            trq: value & hdr_flag::TRQ != 0,
            hlp: value & hdr_flag::HLP != 0,
        }
    }
    /// Encode explicit caller flags without applying a session-specific policy.
    fn as_byte(self) -> u8 {
        (if self.err { hdr_flag::ERR } else { 0 })
            | (if self.atn { hdr_flag::ATN } else { 0 })
            | (if self.srq { hdr_flag::SRQ } else { 0 })
            | (if self.trq { hdr_flag::TRQ } else { 0 })
            | (if self.hlp { hdr_flag::HLP } else { 0 })
    }
}
/// Borrowed parse result. Debug exposes structural metadata and byte counts, never payload values.
pub struct ParsedRecord<'a> {
    pub opcode: u8,
    pub flags: RecordHeaderFlags,
    pub data: &'a [u8],
    pub raw_flag1: u8,
    pub flag2: u8,
    pub reserved: &'a [u8],
    pub extension: &'a [u8],
}
impl fmt::Debug for ParsedRecord<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParsedRecord")
            .field("opcode", &self.opcode)
            .field("flags", &self.flags)
            .field("data_len", &self.data.len())
            .field("extension_len", &self.extension.len())
            .finish()
    }
}
/// Numeric parse failures let bounded consumers reject malformed records without allocating diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordParseError {
    MissingBytes { need: usize, have: usize },
    MissingByte,
    LengthMismatch { declared: u16, actual: usize },
    UnexpectedType { kind: u16 },
    ShortHeader { header: u8 },
}
/// Borrowed fixed-width reads keep this no-allocation GDS core independent of formatted wire errors.
struct RecordReader<'a> {
    data: &'a [u8],
    offset: usize,
}
impl<'a> RecordReader<'a> {
    /// Refuse a complete width before changing the internal cursor.
    fn bytes(&mut self, need: usize) -> Result<&'a [u8], RecordParseError> {
        let have = self.data.len() - self.offset;
        if need > have {
            return Err(RecordParseError::MissingBytes { need, have });
        }
        let start = self.offset;
        self.offset += need;
        Ok(&self.data[start..self.offset])
    }
    /// Preserve the public parser's distinct one-byte EOF diagnostic category.
    fn byte(&mut self) -> Result<u8, RecordParseError> {
        let value = self
            .data
            .get(self.offset)
            .copied()
            .ok_or(RecordParseError::MissingByte)?;
        self.offset += 1;
        Ok(value)
    }
    /// Wire words are big-endian and advance only after both bytes are available.
    fn word(&mut self) -> Result<u16, RecordParseError> {
        let bytes = self.bytes(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }
}
/// A single no-allocation parser owns all GDS validity rules and borrowed payload boundaries.
pub(crate) fn parse_record_core(record: &[u8]) -> Result<ParsedRecord<'_>, RecordParseError> {
    let mut reader = RecordReader {
        data: record,
        offset: 0,
    };
    let ll = reader.word()?;
    if usize::from(ll) != record.len() {
        return Err(RecordParseError::LengthMismatch {
            declared: ll,
            actual: record.len(),
        });
    }
    let kind = reader.word()?;
    if kind != GDS_TYPE {
        return Err(RecordParseError::UnexpectedType { kind });
    }
    let reserved = reader.bytes(2)?;
    let header = reader.byte()?;
    if header < 4 {
        return Err(RecordParseError::ShortHeader { header });
    }
    let raw_flag1 = reader.byte()?;
    let flag2 = reader.byte()?;
    let opcode = reader.byte()?;
    let extension = reader.bytes(usize::from(header - 4))?;
    let data = &record[reader.offset..];
    Ok(ParsedRecord {
        opcode,
        flags: RecordHeaderFlags::from_byte(raw_flag1),
        data,
        raw_flag1,
        flag2,
        reserved,
        extension,
    })
}
/// Public wire diagnostics format numeric failures only after the shared core has rejected the record.
pub fn parse_record(record: &[u8]) -> Result<ParsedRecord<'_>, WireError> {
    parse_record_core(record).map_err(|error| match error {
        RecordParseError::MissingBytes { need, have } => protocol_error(format!(
            "unexpected end of record (need {need}, have {have})"
        )),
        RecordParseError::MissingByte => protocol_error("unexpected end of record (u8)"),
        RecordParseError::LengthMismatch { declared, actual } => protocol_error(format!(
            "record length mismatch: LL={declared}, actual={actual}"
        )),
        RecordParseError::UnexpectedType { kind } => {
            protocol_error(format!("unexpected GDS type 0x{kind:x}"))
        }
        RecordParseError::ShortHeader { header } => {
            protocol_error(format!("variable header too short: {header}"))
        }
    })
}
/// Explicit caller value; generic records keep flag2=0 unless the caller chooses otherwise.
pub const CLIENT_FLAG2: u8 = 0x80;
/// Builder defaults deliberately do not infer client policy from opcode or response type.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecordOptions {
    pub flags: RecordHeaderFlags,
    pub flag2: u8,
}
/// Reject lengths that cannot fit LL before allocating or writing a partial header.
pub fn build_record(opcode: u8, data: &[u8], options: RecordOptions) -> Result<Vec<u8>, WireError> {
    let length = data
        .len()
        .checked_add(10)
        .filter(|length| *length <= 65535)
        .ok_or(WireError::LimitExceeded {
            resource: Resource::RecordBytes,
            limit: 65535,
        })?;
    let mut writer = ByteWriter::new();
    writer
        .u16(length as u16)?
        .u16(GDS_TYPE)?
        .u16(0)?
        .u8(4)?
        .u8(options.flags.as_byte())?
        .u8(options.flag2)?
        .u8(opcode)?
        .bytes(data)?;
    Ok(writer.into_bytes())
}
/// Build the fixed negative-response shape, independent of a session's other flag2 policy.
pub fn build_negative_response(sense: u32) -> Result<Vec<u8>, WireError> {
    build_record(
        0,
        &sense.to_be_bytes(),
        RecordOptions {
            flags: RecordHeaderFlags {
                err: true,
                ..Default::default()
            },
            flag2: 0,
        },
    )
}
