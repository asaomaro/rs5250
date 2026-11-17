//! SQL field layout keeps prefix units independent of codec selection.
//! StrictCodec alone owns character validity; this module only validates complete field boundaries.
//! ACS SQLChar/SQLGraphic/SQLVarcharBase/SQLBinary/SQLVarbinary and inline LOB raw-conversion facts:
//! 20261117-native-hostserver-database F41.
use super::{ErrorKind, OperationWork, Result, ScalarType, charge};
use ts5250_ebcdic::strict::{StrictCodec, StrictError};

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub prefix: usize,
    unit: usize,
}
impl Layout {
    /// Select native field units, never infer VARCHAR/GRAPHIC semantics from the CCSID.
    pub fn new(kind: ScalarType) -> Self {
        use ScalarType::*;
        match kind {
            Varchar | LongVarchar | Varbinary => Self { prefix: 2, unit: 1 },
            Vargraphic | LongVargraphic => Self { prefix: 2, unit: 2 },
            Blob | Clob => Self { prefix: 4, unit: 1 },
            Dbclob => Self { prefix: 4, unit: 2 },
            Graphic => Self { prefix: 0, unit: 2 },
            Char | Binary => Self { prefix: 0, unit: 1 },
            _ => unreachable!("payload layout class"),
        }
    }
    /// Admit complete physical units and enough space for a prefix before any payload indexing.
    pub fn validate(self, width: usize, ccsid: Option<u16>) -> Result<()> {
        let body = width
            .checked_sub(self.prefix)
            .ok_or(ErrorKind::InvalidLength)?;
        let two_byte = self.unit == 2
            || (self.prefix == 0
                && ccsid.is_some_and(|cp| {
                    matches!(cp, 300 | 16684 | 1200 | 13488 | 17584 | 1202 | 13490)
                }));
        if two_byte && !body.is_multiple_of(2) {
            return Err(ErrorKind::InvalidLength.into());
        }
        Ok(())
    }
    /// Validate the declared payload span; unused variable-field tail remains uninterpreted.
    pub fn payload(self, bytes: &[u8]) -> Result<&[u8]> {
        if self.prefix == 0 {
            return Ok(bytes);
        }
        let count = if self.prefix == 2 {
            usize::from(u16::from_be_bytes(
                bytes[..2].try_into().expect("validated prefix"),
            ))
        } else {
            usize::try_from(i32::from_be_bytes(
                bytes[..4].try_into().expect("validated prefix"),
            ))
            .map_err(|_| ErrorKind::InvalidLength)?
        };
        let length = count.checked_mul(self.unit).ok_or(ErrorKind::Overflow)?;
        let end = self.prefix.checked_add(length).ok_or(ErrorKind::Overflow)?;
        bytes
            .get(self.prefix..end)
            .ok_or_else(|| ErrorKind::InvalidLength.into())
    }
    /// Count physical bytes into exact wire units before emission, refusing truncation and wrap.
    pub fn encoded_prefix(self, length: usize) -> Result<[u8; 4]> {
        let mut prefix = [0; 4];
        if self.prefix == 0 {
            return Ok(prefix);
        }
        if !length.is_multiple_of(self.unit) {
            return Err(ErrorKind::InvalidLength.into());
        }
        let units = length / self.unit;
        if self.prefix == 2 {
            prefix[..2].copy_from_slice(
                &u16::try_from(units)
                    .map_err(|_| ErrorKind::InvalidLength)?
                    .to_be_bytes(),
            );
        } else {
            prefix.copy_from_slice(
                &i32::try_from(units)
                    .map_err(|_| ErrorKind::InvalidLength)?
                    .to_be_bytes(),
            );
        }
        Ok(prefix)
    }
}
/// Graphic forms require one explicit two-byte codec; CCSID65535 is a separate binary mapping concern.
pub(super) fn codec(kind: ScalarType, ccsid: u16) -> Result<StrictCodec> {
    if ccsid == 65535
        || (matches!(
            kind,
            ScalarType::Graphic
                | ScalarType::Vargraphic
                | ScalarType::LongVargraphic
                | ScalarType::Dbclob
        ) && !matches!(ccsid, 300 | 16684 | 1200 | 13488))
    {
        return Err(ErrorKind::UnsupportedCcsid.into());
    }
    StrictCodec::new(u32::from(ccsid)).map_err(text_error)
}
/// Convert strict failures to payload-free SQL classifications without copying codec internals.
pub(super) fn text_error(error: StrictError) -> super::super::error::DatabaseError {
    match error {
        StrictError::Unsupported => ErrorKind::UnsupportedCcsid,
        StrictError::Overflow => ErrorKind::Overflow,
        StrictError::OutputTooSmall => ErrorKind::OutputTooSmall,
        StrictError::InvalidText | StrictError::Unmappable => ErrorKind::InvalidValue,
    }
    .into()
}
pub(super) struct TextPlan {
    codec: StrictCodec,
    pub layout: Layout,
    pub encoded: usize,
    prefix: [u8; 4],
    pad: [u8; 8],
    pad_length: usize,
}
impl TextPlan {
    /// Count the complete immutable input and all padding boundaries before caller-buffer mutation.
    pub fn new(
        kind: ScalarType,
        width: usize,
        ccsid: u16,
        text: &str,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        let codec = codec(kind, ccsid)?;
        let layout = Layout::new(kind);
        charge(work, text.len())?;
        let encoded = codec.encoded_len(text).map_err(text_error)?;
        let capacity = width
            .checked_sub(layout.prefix)
            .ok_or(ErrorKind::InvalidLength)?;
        let remaining = capacity
            .checked_sub(encoded)
            .ok_or(ErrorKind::InvalidLength)?;
        let prefix = layout.encoded_prefix(encoded)?;
        let mut pad = [0; 8];
        let mut pad_length = 0;
        if layout.prefix == 0 && remaining != 0 {
            let padding = if kind == ScalarType::Graphic && matches!(ccsid, 300 | 16684) {
                "\u{3000}"
            } else {
                " "
            };
            charge(
                work,
                padding
                    .len()
                    .checked_mul(2)
                    .and_then(|n| n.checked_add(pad.len()))
                    .ok_or(ErrorKind::Overflow)?,
            )?;
            pad_length = codec.encode_into(padding, &mut pad).map_err(text_error)?;
            if !remaining.is_multiple_of(pad_length) {
                return Err(ErrorKind::InvalidLength.into());
            }
        }
        Ok(Self {
            codec,
            layout,
            encoded,
            prefix,
            pad,
            pad_length,
        })
    }
    /// Charge both codec passes, emitted bytes, and a full field initialization before writing.
    pub fn emit_work(&self, text_length: usize, width: usize) -> Result<usize> {
        text_length
            .checked_mul(2)
            .and_then(|n| width.checked_mul(2).and_then(|w| n.checked_add(w)))
            .and_then(|n| n.checked_add(self.layout.prefix))
            .ok_or_else(|| ErrorKind::Overflow.into())
    }
    /// Emit only a previously admitted immutable text plan; all fallible validation already completed.
    pub fn emit(&self, text: &str, out: &mut [u8]) {
        out.fill(0);
        out[..self.layout.prefix].copy_from_slice(&self.prefix[..self.layout.prefix]);
        let end = self.layout.prefix + self.encoded;
        self.codec
            .encode_into(text, &mut out[self.layout.prefix..end])
            .expect("validated immutable text plan");
        if self.pad_length != 0 {
            for (index, byte) in out[end..].iter_mut().enumerate() {
                *byte = self.pad[index % self.pad_length];
            }
        }
    }
}
pub(super) struct BytesPlan {
    layout: Layout,
    prefix: [u8; 4],
}
impl BytesPlan {
    /// Validate fixed padding or variable prefix capacity without examining binary contents.
    pub fn new(kind: ScalarType, width: usize, length: usize) -> Result<Self> {
        let layout = Layout::new(kind);
        if length > width - layout.prefix {
            return Err(ErrorKind::InvalidLength.into());
        }
        Ok(Self {
            layout,
            prefix: layout.encoded_prefix(length)?,
        })
    }
    /// Count initialization, payload copy, and prefix writes independently.
    pub fn emit_work(&self, length: usize, width: usize) -> Result<usize> {
        width
            .checked_add(length)
            .and_then(|n| n.checked_add(self.layout.prefix))
            .ok_or_else(|| ErrorKind::Overflow.into())
    }
    /// Initialize the whole field so previous contents never leak through unused variable tails.
    pub fn emit(&self, bytes: &[u8], out: &mut [u8]) {
        out.fill(0);
        out[..self.layout.prefix].copy_from_slice(&self.prefix[..self.layout.prefix]);
        out[self.layout.prefix..self.layout.prefix + bytes.len()].copy_from_slice(bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_lob_prefix_overflow_is_checked_without_large_allocations() {
        let beyond = (i32::MAX as usize) + 1;
        assert_eq!(
            Layout::new(ScalarType::Blob)
                .encoded_prefix(beyond)
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidLength
        );
        if let Some(bytes) = beyond.checked_mul(2) {
            assert_eq!(
                Layout::new(ScalarType::Dbclob)
                    .encoded_prefix(bytes)
                    .unwrap_err()
                    .kind(),
                ErrorKind::InvalidLength
            );
        }
        assert_eq!(
            Layout::new(ScalarType::Varbinary)
                .encoded_prefix(65535)
                .unwrap(),
            [0xFF, 0xFF, 0, 0]
        );
        assert_eq!(
            Layout::new(ScalarType::Varbinary)
                .encoded_prefix(65536)
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidLength
        );
        assert_eq!(
            Layout::new(ScalarType::Vargraphic)
                .encoded_prefix(3)
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidLength
        );
    }
}
