//! Exact host values share strict conversion with ebcdic; the caller owns budgets and wire/raw lifetime.
//! AS400PackedDecimal/AS400ZonedDecimal and BinaryConverter facts: native-hostserver-program F20/N6.
//! NaN payloads deliberately remain raw bits instead of reproducing ACS's measured canonicalization.
use super::{
    error::{ErrorKind, ProgramError, Result},
    limits::{Budget, ProgramLimits, Resource},
};
use crate::{
    numeric::{Decimal, DecimalType},
    secret::SecretBytes,
};
use std::fmt;
use ts5250_ebcdic::strict::{StrictCodec, StrictError};
use zeroize::{Zeroize, Zeroizing};
/// Fixed text always has an explicit padding policy; decoding never trims padding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Padding {
    Exact,
    Zero,
    Space,
}
/// Public descriptors contain only type and dimensions, never a caller value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    RawBytes {
        width: usize,
    },
    Text {
        ccsid: u32,
        width: usize,
        padding: Padding,
    },
    I16,
    I32,
    I64,
    U16,
    U32,
    U64,
    F32Bits,
    F64Bits,
    Packed {
        digits: u8,
        scale: u8,
    },
    Zoned {
        digits: u8,
        scale: u8,
    },
}
/// Values never format their numeric bits, text or raw contents implicitly.
pub enum Value {
    Raw(SecretBytes),
    Text(Zeroizing<String>),
    I16(i16),
    I32(i32),
    I64(i64),
    U16(u16),
    U32(u32),
    U64(u64),
    F32Bits(u32),
    F64Bits(u64),
    Decimal(Decimal),
}
impl Value {
    /// Take ownership before any text conversion can reject the input.
    pub fn text(text: String) -> Self {
        Self::Text(Zeroizing::new(text))
    }
}
macro_rules! redacted {($($name:ty),*)=>{$(impl fmt::Debug for $name {fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {f.write_str(concat!(stringify!($name)," { redacted }"))}} impl fmt::Display for $name {fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {f.write_str(concat!(stringify!($name)," { redacted }"))}})*};}
redacted!(Value);
/// Translate codec failures without retaining source text or external causes.
pub(crate) fn text_error(e: StrictError) -> ProgramError {
    match e {
        StrictError::Unsupported => ErrorKind::UnsupportedCcsid,
        StrictError::Overflow => ErrorKind::Overflow,
        StrictError::OutputTooSmall => ErrorKind::OutputTooSmall,
        _ => ErrorKind::InvalidText,
    }
    .into()
}
impl ValueType {
    /// Validate descriptor dimensions and return its exact wire width.
    pub fn width(self) -> Result<usize> {
        Ok(match self {
            Self::RawBytes { width } | Self::Text { width, .. } => width,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32Bits => 4,
            Self::I64 | Self::U64 | Self::F64Bits => 8,
            Self::Packed { digits, scale } => DecimalType::Packed { digits, scale }.width()?,
            Self::Zoned { digits, scale } => DecimalType::Zoned { digits, scale }.width()?,
        })
    }
    /// Fully validate a value before allocation or caller-buffer mutation.
    pub fn encoded_len(self, value: &Value, limits: &ProgramLimits) -> Result<usize> {
        let width = self.width()?;
        limits.check(Resource::ArgumentBytes, width)?;
        match (self, value) {
            (Self::RawBytes { .. }, Value::Raw(bytes)) if bytes.len() == width => {}
            (Self::Text { ccsid, padding, .. }, Value::Text(text)) => {
                let codec = StrictCodec::new(ccsid).map_err(text_error)?;
                let n = codec.encoded_len(text).map_err(text_error)?;
                let remain = width.checked_sub(n).ok_or(ErrorKind::InvalidWidth)?;
                padding_pattern(codec, padding, remain)?;
            }
            (Self::I16, Value::I16(_))
            | (Self::I32, Value::I32(_))
            | (Self::I64, Value::I64(_))
            | (Self::U16, Value::U16(_))
            | (Self::U32, Value::U32(_))
            | (Self::U64, Value::U64(_))
            | (Self::F32Bits, Value::F32Bits(_))
            | (Self::F64Bits, Value::F64Bits(_)) => {}
            (
                Self::Packed { digits, scale } | Self::Zoned { digits, scale },
                Value::Decimal(decimal),
            ) => {
                let kind = if matches!(self, Self::Packed { .. }) {
                    DecimalType::Packed { digits, scale }
                } else {
                    DecimalType::Zoned { digits, scale }
                };
                kind.encoded_len(decimal)?;
            }
            _ => return Err(ErrorKind::InvalidValue.into()),
        }
        Ok(width)
    }
    /// Emit only after a complete count pass; failure leaves the caller's entire slice unchanged.
    pub fn encode_into(
        self,
        value: &Value,
        out: &mut [u8],
        limits: &ProgramLimits,
    ) -> Result<usize> {
        let n = self.encoded_len(value, limits)?;
        if out.len() < n {
            return Err(ErrorKind::OutputTooSmall.into());
        }
        let out = &mut out[..n];
        match (self, value) {
            (Self::RawBytes { .. }, Value::Raw(bytes)) => out.copy_from_slice(bytes.expose()),
            (Self::Text { ccsid, padding, .. }, Value::Text(text)) => {
                let codec = StrictCodec::new(ccsid).map_err(text_error)?;
                let len = codec.encoded_len(text).map_err(text_error)?;
                let (pattern, plen) = padding_pattern(codec, padding, n - len)?;
                codec.encode_into(text, out).map_err(text_error)?;
                if plen > 0 {
                    for (i, b) in out[len..].iter_mut().enumerate() {
                        *b = pattern[i % plen]
                    }
                }
            }
            (Self::Packed { digits, scale }, Value::Decimal(decimal)) => {
                DecimalType::Packed { digits, scale }.encode_into(decimal, out)?;
            }
            (Self::Zoned { digits, scale }, Value::Decimal(decimal)) => {
                DecimalType::Zoned { digits, scale }.encode_into(decimal, out)?;
            }
            (_, Value::I16(v)) => out.copy_from_slice(&v.to_be_bytes()),
            (_, Value::I32(v)) => out.copy_from_slice(&v.to_be_bytes()),
            (_, Value::I64(v)) => out.copy_from_slice(&v.to_be_bytes()),
            (_, Value::U16(v)) => out.copy_from_slice(&v.to_be_bytes()),
            (_, Value::U32(v) | Value::F32Bits(v)) => out.copy_from_slice(&v.to_be_bytes()),
            (_, Value::U64(v) | Value::F64Bits(v)) => out.copy_from_slice(&v.to_be_bytes()),
            _ => unreachable!("validated value type"),
        };
        Ok(n)
    }
    /// Allocate exactly one erased output after validation and cumulative admission.
    pub fn encode_owned(self, value: &Value, budget: &mut Budget) -> Result<SecretBytes> {
        let n = self.encoded_len(value, budget.limits())?;
        let mut out = budget.bytes(n)?;
        self.encode_into(value, &mut out, budget.limits())?;
        Ok(SecretBytes::new(std::mem::take(&mut *out)))
    }
    /// Decode an exact region; raw wire remains separately owned by the reply consumer.
    pub fn decode(self, bytes: &[u8], budget: &mut Budget) -> Result<Value> {
        let width = self.width()?;
        budget.limits().check(Resource::ArgumentBytes, width)?;
        if bytes.len() != width {
            return Err(ErrorKind::InvalidWidth.into());
        }
        macro_rules! number {
            ($variant:ident,$ty:ty) => {
                Value::$variant(<$ty>::from_be_bytes(
                    bytes.try_into().expect("validated width"),
                ))
            };
        }
        Ok(match self {
            Self::RawBytes { .. } => {
                let mut out = budget.bytes(width)?;
                out.copy_from_slice(bytes);
                Value::Raw(SecretBytes::new(std::mem::take(&mut *out)))
            }
            Self::Text { ccsid, .. } => {
                let codec = StrictCodec::new(ccsid).map_err(text_error)?;
                let n = codec.decoded_len(bytes).map_err(text_error)?;
                let mut out = budget.bytes(n)?;
                codec.decode_into(bytes, &mut out).map_err(text_error)?;
                Value::Text(Zeroizing::new(
                    String::from_utf8(std::mem::take(&mut *out)).expect("strict UTF8 output"),
                ))
            }
            Self::I16 => number!(I16, i16),
            Self::I32 => number!(I32, i32),
            Self::I64 => number!(I64, i64),
            Self::U16 => number!(U16, u16),
            Self::U32 => number!(U32, u32),
            Self::U64 => number!(U64, u64),
            Self::F32Bits => number!(F32Bits, u32),
            Self::F64Bits => number!(F64Bits, u64),
            Self::Packed { digits, scale } | Self::Zoned { digits, scale } => {
                let kind = if matches!(self, Self::Packed { .. }) {
                    DecimalType::Packed { digits, scale }
                } else {
                    DecimalType::Zoned { digits, scale }
                };
                let count = kind.decoded_len(bytes)?;
                let mut out = budget.bytes(count)?;
                let negative = kind.decode_into(bytes, &mut out)?;
                Value::Decimal(Decimal::new(negative, std::mem::take(&mut *out), scale)?)
            }
        })
    }
}
/// Validate a repeatable, complete strict padding unit without allocating a padded temporary value.
fn padding_pattern(
    codec: StrictCodec,
    padding: Padding,
    remaining: usize,
) -> Result<([u8; 8], usize)> {
    let mut pattern = [0; 8];
    if remaining == 0 {
        return Ok((pattern, 0));
    }
    let len = match padding {
        Padding::Exact => return Err(ErrorKind::InvalidWidth.into()),
        Padding::Space => codec.encode_into(" ", &mut pattern).map_err(text_error)?,
        Padding::Zero => {
            if codec.decoded_len(&pattern[..1]).is_ok() {
                1
            } else {
                codec.decoded_len(&pattern[..2]).map_err(text_error)?;
                2
            }
        }
    };
    if !remaining.is_multiple_of(len) {
        return Err(ErrorKind::InvalidWidth.into());
    }
    Ok((pattern, len))
}

impl Drop for Value {
    fn drop(&mut self) {
        match self {
            Self::I16(v) => v.zeroize(),
            Self::I32(v) => v.zeroize(),
            Self::I64(v) => v.zeroize(),
            Self::U16(v) => v.zeroize(),
            Self::U32(v) | Self::F32Bits(v) => v.zeroize(),
            Self::U64(v) | Self::F64Bits(v) => v.zeroize(),
            _ => {}
        }
    }
}
