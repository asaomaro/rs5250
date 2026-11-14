//! Original anchor: packages/tn5250/src/protocol/gds.ts::parseRecord/buildRecord/buildNegativeResponse.
//! CLIENT_FLAG2/negative facts: ACS DS5250::sendAll/sendAid/tokenizeData; work research F8.
//! Flag2 remains caller policy; the former blanket-0x80 claim is withdrawn.
//! GDS byte layout and error precedence follow the saved protocol contract.
//! Extra header fields remain borrowed so future consumers need not reparse or lose them.
use super::{
    bytes::{ByteReader, ByteWriter, protocol_error},
    constants::{GDS_TYPE, hdr_flag},
};
use crate::{Resource, WireError};
use std::fmt;

/// Legacy five decoded flag bits; unrecognized bits remain separately available on ParsedRecord.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecordHeaderFlags {
    pub err: bool,
    pub atn: bool,
    pub srq: bool,
    pub trq: bool,
    pub hlp: bool,
}
impl RecordHeaderFlags {
    /// Decode only legacy bits while ParsedRecord separately retains all original bits.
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
/// Parse length before type/header details to preserve original error priority and messages.
pub fn parse_record(record: &[u8]) -> Result<ParsedRecord<'_>, WireError> {
    let mut reader = ByteReader::new(record);
    let ll = reader.u16()?;
    if usize::from(ll) != record.len() {
        return Err(protocol_error(format!(
            "record length mismatch: LL={ll}, actual={}",
            record.len()
        )));
    }
    let kind = reader.u16()?;
    if kind != GDS_TYPE {
        return Err(protocol_error(format!("unexpected GDS type 0x{kind:x}")));
    }
    let reserved = reader.bytes(2)?;
    let header = reader.u8()?;
    if header < 4 {
        return Err(protocol_error(format!(
            "variable header too short: {header}"
        )));
    }
    let raw_flag1 = reader.u8()?;
    let flag2 = reader.u8()?;
    let opcode = reader.u8()?;
    let extension = reader.bytes(usize::from(header - 4))?;
    let data = &record[reader.offset()..];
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
