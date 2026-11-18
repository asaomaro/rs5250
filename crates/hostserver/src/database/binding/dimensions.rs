//! Source getter precision/type facts differ from received metadata and from decoded value state.
//! Reference facts: SQLDataFactory.newData and scalar getters, including pristine
//! SQLDate/SQLTime/SQLTimestamp reservations; no vendor expression is copied.
//! 20261117-native-hostserver-database/research.md F57 contains the independent 27-case oracle.
use super::*;
use crate::database::value::ScalarType as Type;
use ts5250_ebcdic::strict::{StrictCodec, StrictError};
use zeroize::Zeroizing;

pub(super) struct Canonical {
    pub(super) outbound: NativeScalarMetadata,
    pub(super) scalar: Option<ValueDescriptor>,
}
impl Canonical {
    /// Derive only the confirmed Source class dimensions; raw CCSID aliases remain raw on wire.
    pub(super) fn new(field: &ColumnDescriptor, work: &mut OperationWork<'_>) -> Result<Self> {
        let native = field.native();
        let width = native.width();
        let raw_type = native.sql_type() & 0xfffe;
        let (kind, scalar, precision, scale, sql_type) = match field.class() {
            FieldClass::Array | FieldClass::Scalar(CellDescriptor::Unsupported(_)) => {
                return Err(Kind::UnsupportedType.into());
            }
            FieldClass::Locator(kind) => {
                if width != 4 {
                    return Err(Kind::UnsupportedType.into());
                }
                let max = field
                    .locator_metadata()
                    .ok_or(Kind::Internal)?
                    .maximum
                    .unwrap_or(-1);
                let sql_type = match kind {
                    LocatorKind::Blob => 960,
                    LocatorKind::Clob => 964,
                    LocatorKind::Dbclob => 968,
                };
                return Ok(Self {
                    outbound: NativeScalarMetadata::new(
                        sql_type | 1,
                        native.ccsid(),
                        width,
                        max as u16 as i16,
                        0,
                    ),
                    scalar: None,
                });
            }
            FieldClass::Scalar(CellDescriptor::Known(descriptor)) => {
                let kind = descriptor.scalar_type();
                let (precision, scale) = match kind {
                    Type::Signed16 => (5, native.scale()),
                    Type::Signed32 => (10, native.scale()),
                    Type::Signed64 => (19, 0),
                    Type::F32Bits => (24, 0),
                    Type::F64Bits => (53, 0),
                    Type::Boolean => (1, 0),
                    Type::Packed | Type::Zoned => (descriptor.precision(), descriptor.scale()),
                    Type::Char | Type::Binary => (low16(width), 0),
                    Type::Varchar | Type::LongVarchar | Type::Varbinary => {
                        (low16(width.checked_sub(2).ok_or(Kind::InvalidLength)?), 0)
                    }
                    Type::Graphic => (low16(width / 2), 0),
                    Type::Vargraphic | Type::LongVargraphic => (
                        low16(width.checked_sub(2).ok_or(Kind::InvalidLength)? / 2),
                        0,
                    ),
                    Type::Blob | Type::Clob => {
                        (low16(width.checked_sub(4).ok_or(Kind::InvalidLength)?), 0)
                    }
                    Type::Dbclob => (
                        low16(width.checked_sub(4).ok_or(Kind::InvalidLength)? / 2),
                        0,
                    ),
                    Type::Date => (10, 0),
                    Type::Time => (8, 0),
                    Type::Timestamp => (
                        low16(width),
                        if width == 19 {
                            0
                        } else {
                            i16::try_from(width.checked_sub(20).ok_or(Kind::InvalidLength)?)
                                .map_err(|_| Kind::InvalidLength)?
                        },
                    ),
                };
                let sql_type = if kind == Type::Blob && raw_type == 408 && native.ccsid() == 65535 {
                    404
                } else {
                    raw_type
                };
                (kind, descriptor, precision, scale, sql_type)
            }
        };
        // Charset class validation has a fixed alphabet bound in the shared descriptor constructors.
        charge(work, 256)?;
        let descriptor = if matches!(kind, Type::Date | Type::Time | Type::Timestamp) {
            ValueDescriptor::temporal(
                kind,
                width,
                precision,
                scale,
                scalar.ccsid().ok_or(Kind::Internal)?,
            )?
        } else if matches!(
            kind,
            Type::Char
                | Type::Varchar
                | Type::LongVarchar
                | Type::Graphic
                | Type::Vargraphic
                | Type::LongVargraphic
                | Type::Clob
                | Type::Dbclob
        ) {
            ValueDescriptor::text(
                kind,
                width,
                precision,
                scale,
                scalar.ccsid().ok_or(Kind::Internal)?,
            )?
        } else {
            ValueDescriptor::new(kind, width, precision, scale)?
        };
        Ok(Self {
            outbound: NativeScalarMetadata::new(
                sql_type | 1,
                native.ccsid(),
                width,
                precision,
                scale,
            ),
            scalar: Some(descriptor),
        })
    }
}
/// A short precision setter preserves its low bits; the independent physical width remains wide.
fn low16(value: usize) -> i16 {
    (value & usize::from(u16::MAX)) as u16 as i16
}

pub(super) enum Reservation {
    Zero,
    Boolean,
    Packed,
    Zoned,
    Temporal {
        bytes: Zeroizing<[u8; 32]>,
        length: usize,
    },
}
impl Reservation {
    /// Pristine output fields are not normal empty inputs; temporal placeholders may be invalid dates.
    pub(super) fn new(descriptor: ValueDescriptor, work: &mut OperationWork<'_>) -> Result<Self> {
        match descriptor.scalar_type() {
            Type::Boolean => Ok(Self::Boolean),
            Type::Packed => Ok(Self::Packed),
            Type::Zoned => Ok(Self::Zoned),
            Type::Date | Type::Time | Type::Timestamp => {
                let width = descriptor.width();
                if width > 32 {
                    return Err(Kind::InvalidLength.into());
                }
                // Two bounded zeroizing arrays, formatting/UTF8 validation and all strict codec passes.
                charge(work, add(64, mul(width, 8)?)?)?;
                let mut ascii = Zeroizing::new([0u8; 32]);
                match descriptor.scalar_type() {
                    Type::Date => ascii[..10].copy_from_slice(b"0000-01-00"),
                    Type::Time => ascii[..8].copy_from_slice(b"00.00.00"),
                    Type::Timestamp => {
                        ascii[..19].copy_from_slice(b"0000-01-00-00.00.00");
                        if width != 19 {
                            ascii[19] = b'.';
                            ascii[20..width].fill(b'0');
                        }
                    }
                    _ => unreachable!("temporal reservation"),
                }
                let codec = StrictCodec::new(u32::from(descriptor.ccsid().ok_or(Kind::Internal)?))
                    .map_err(text_error)?;
                let text =
                    std::str::from_utf8(&ascii[..width]).expect("literal ASCII output reservation");
                if codec.encoded_len(text).map_err(text_error)? != width {
                    return Err(Kind::InvalidLength.into());
                }
                let mut bytes = Zeroizing::new([0u8; 32]);
                let length = codec
                    .encode_into(text, &mut bytes[..width])
                    .map_err(text_error)?;
                Ok(Self::Temporal { bytes, length })
            }
            _ => Ok(Self::Zero),
        }
    }
    /// Emission initializes or copies one exact physical slot; no scalar validation can fail here.
    pub(super) fn emit_work(&self, width: usize) -> usize {
        width
    }
    /// Never expose a reservation as a typed normal value or route it through NULL handling.
    pub(super) fn emit(&self, out: &mut [u8]) {
        match self {
            Self::Zero => out.fill(0),
            Self::Boolean => out.fill(0xf0),
            Self::Packed => {
                out.fill(0);
                *out.last_mut().expect("validated packed width") = 0x0f;
            }
            Self::Zoned => out.fill(0xf0),
            Self::Temporal { bytes, length } => {
                debug_assert_eq!(out.len(), *length);
                out.copy_from_slice(&bytes[..*length]);
            }
        }
    }
}
fn text_error(error: StrictError) -> super::super::error::DatabaseError {
    match error {
        StrictError::Unsupported => Kind::UnsupportedCcsid,
        StrictError::Overflow => Kind::Overflow,
        StrictError::OutputTooSmall => Kind::OutputTooSmall,
        StrictError::InvalidText | StrictError::Unmappable => Kind::InvalidValue,
    }
    .into()
}
