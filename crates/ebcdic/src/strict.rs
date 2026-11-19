//! Full-value conversion for bounded protocol values, without text-file BOM/NEL normalization.
//! Caller owns allocation, budgets and erasure. Count and emit use one immutable walk (native-hostserver-program architecture C1).
use crate::{
    codec::{Codec, CodecMode, ScalarBytes},
    tables::{self, MbcsTable, SbcsTable},
};
use std::{error::Error as StdError, fmt};
use zeroize::Zeroizing;

/// Fixed local failures never retain a scalar, byte sequence, or external diagnostic cause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrictError {
    Unsupported,
    InvalidText,
    Unmappable,
    OutputTooSmall,
    Overflow,
}
impl StrictError {
    /// Stable classifications may be logged without including input contents.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::InvalidText => "invalid_text",
            Self::Unmappable => "unmappable",
            Self::OutputTooSmall => "output_too_small",
            Self::Overflow => "overflow",
        }
    }
}
impl fmt::Display for StrictError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
impl StdError for StrictError {}
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Utf8,
    Utf16 { little: bool },
    Ebcdic(Codec),
    Latin1,
    Sbcs(&'static SbcsTable),
    Mbcs(&'static MbcsTable),
}
/// Allocation-free conversion configuration contains only an encoding family and immutable table references.
#[derive(Clone, Copy)]
pub struct StrictCodec {
    pub(crate) kind: Kind,
}
impl fmt::Debug for StrictCodec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StrictCodec")
    }
}
impl StrictCodec {
    /// Admit only UTF8, explicit-endian UTF16, or the existing SBCS/mixed/pure DBCS codec families.
    pub fn new(ccsid: u32) -> Result<Self, StrictError> {
        let kind = match ccsid {
            1208 => Kind::Utf8,
            1200 | 13488 | 17584 => Kind::Utf16 { little: false },
            1202 | 13490 => Kind::Utf16 { little: true },
            16684 | 300 => Kind::Ebcdic(
                crate::pure_dbcs_codec_for_ccsid(ccsid).map_err(|_| StrictError::Unsupported)?,
            ),
            _ => Kind::Ebcdic(crate::codec_for_ccsid(ccsid).map_err(|_| StrictError::Unsupported)?),
        };
        Ok(Self { kind })
    }
    /// File contents also use PC and ISO encodings outside the protocol-field codec set.
    pub fn for_text(ccsid: u32) -> Result<Self, StrictError> {
        let kind = if ccsid == 819 {
            Kind::Latin1
        } else if let Some(table) = tables::text_table(ccsid) {
            Kind::Sbcs(table)
        } else if let Some(table) = tables::mbcs_table(ccsid) {
            Kind::Mbcs(table)
        } else {
            return Self::new(ccsid);
        };
        Ok(Self { kind })
    }
    /// Identify explicit-endian UTF16 for consumers whose wire offsets are UTF16 code units.
    pub const fn is_utf16(&self) -> bool {
        matches!(self.kind, Kind::Utf16 { .. })
    }

    /// Validate every scalar and compute the exact wire byte count, including required mixed shift bytes.
    pub fn encoded_len(&self, text: &str) -> Result<usize, StrictError> {
        self.encode_walk(text, |_| {})
    }
    /// Validate the entire immutable input and capacity before changing any output; success touches only the used prefix.
    pub fn encode_into(&self, text: &str, out: &mut [u8]) -> Result<usize, StrictError> {
        let size = self.encoded_len(text)?;
        if out.len() < size {
            return Err(StrictError::OutputTooSmall);
        }
        let mut at = 0;
        self.encode_walk(text, |bytes| {
            out[at..at + bytes.len()].copy_from_slice(bytes);
            at += bytes.len();
        })
    }
    /// Count UTF8 output bytes after validating the complete encoded value; BOM and NEL remain actual characters.
    pub fn decoded_len(&self, bytes: &[u8]) -> Result<usize, StrictError> {
        self.decode_walk(bytes, |_| {})
    }
    /// Decode into caller-owned UTF8 storage without partial writes on malformed data or insufficient capacity.
    pub fn decode_into(&self, bytes: &[u8], out: &mut [u8]) -> Result<usize, StrictError> {
        let size = self.decoded_len(bytes)?;
        if out.len() < size {
            return Err(StrictError::OutputTooSmall);
        }
        let mut at = 0;
        self.decode_walk(bytes, |chunk| {
            out[at..at + chunk.len()].copy_from_slice(chunk);
            at += chunk.len();
        })
    }
    /// One walker performs validation and length arithmetic for both passes; input and tables cannot change between them.
    fn encode_walk(&self, text: &str, mut emit: impl FnMut(&[u8])) -> Result<usize, StrictError> {
        let mut output = Output {
            length: 0,
            emit: &mut emit,
        };
        match self.kind {
            Kind::Utf8 => output.bytes(text.as_bytes())?,
            Kind::Utf16 { little } => {
                for unit in text.encode_utf16() {
                    let pair = if little {
                        unit.to_le_bytes()
                    } else {
                        unit.to_be_bytes()
                    };
                    output.bytes(&pair)?;
                }
            }
            Kind::Latin1 => {
                for ch in text.chars() {
                    let byte = u8::try_from(u32::from(ch)).map_err(|_| StrictError::Unmappable)?;
                    output.bytes(&[byte])?;
                }
            }
            Kind::Sbcs(table) => {
                for ch in text.chars() {
                    let value = u32::from(ch);
                    let byte = table.encode.get(value).ok_or(StrictError::Unmappable)? as u8;
                    if table.decode(byte) != value || ch == '\u{fffd}' {
                        return Err(StrictError::Unmappable);
                    }
                    output.bytes(&[byte])?;
                }
            }
            Kind::Mbcs(table) => {
                for ch in text.chars() {
                    let value = u32::from(ch);
                    let key = table.encode.get(value).ok_or(StrictError::Unmappable)?;
                    if table.decode.get(key) != Some(value) {
                        return Err(StrictError::Unmappable);
                    }
                    let pair = (key as u16).to_be_bytes();
                    output.bytes(if key >> 16 == 2 { &pair } else { &pair[1..] })?;
                }
            }
            Kind::Ebcdic(codec) => {
                let mut shifted = false;
                for ch in text.chars() {
                    match codec
                        .scalar_bytes(u32::from(ch))
                        .ok_or(StrictError::Unmappable)?
                    {
                        ScalarBytes::Single(byte) => {
                            if codec.mode() == CodecMode::Mixed && byte == crate::SO {
                                return Err(StrictError::Unmappable);
                            }
                            if codec.single_scalar(byte) != Some(u32::from(ch)) {
                                return Err(StrictError::Unmappable);
                            }
                            if shifted {
                                output.bytes(&[crate::SI])?;
                                shifted = false;
                            }
                            output.bytes(&[byte])?;
                        }
                        ScalarBytes::Pair(pair) => {
                            // Only SI controls the DBCS state; SO and a shift-valued second byte remain pair data.
                            if codec.mode() == CodecMode::Mixed && pair[0] == crate::SI {
                                return Err(StrictError::Unmappable);
                            }
                            if codec.pair_scalar(pair[0], pair[1]) != Some(u32::from(ch)) {
                                return Err(StrictError::Unmappable);
                            }
                            if codec.mode() == CodecMode::Mixed && !shifted {
                                output.bytes(&[crate::SO])?;
                                shifted = true;
                            }
                            output.bytes(&pair)?;
                        }
                    }
                }
                if shifted {
                    output.bytes(&[crate::SI])?;
                }
            }
        }
        Ok(output.length)
    }
    /// Decode does not require canonical re-encoding: valid aliases and empty legal shift segments remain admissible.
    fn decode_walk(&self, bytes: &[u8], emit: impl FnMut(&[u8])) -> Result<usize, StrictError> {
        crate::strict_stream::decode_complete(self.kind, bytes, emit)
    }
}
/// Every emitted chunk advances the same checked byte count before any caller-supplied write callback runs.
pub(crate) struct Output<'a, F> {
    pub(crate) length: usize,
    pub(crate) emit: &'a mut F,
}
impl<F: FnMut(&[u8])> Output<'_, F> {
    /// Count uses a no-op sink; emit uses the same sequence only after a successful full count.
    pub(crate) fn bytes(&mut self, bytes: &[u8]) -> Result<(), StrictError> {
        self.length = self
            .length
            .checked_add(bytes.len())
            .ok_or(StrictError::Overflow)?;
        (self.emit)(bytes);
        Ok(())
    }
    /// UTF8 has a fixed four-byte stack scratch; no String or temporary Vec is needed.
    pub(crate) fn scalar(&mut self, scalar: char) -> Result<(), StrictError> {
        let mut scratch = Zeroizing::new([0; 4]);
        self.bytes(scalar.encode_utf8(&mut *scratch).as_bytes())
    }
}
