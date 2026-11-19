//! The fixed layout uses the column's codec and the default field value for a typed NULL.
//! Facts: ACS Record::setField and AS400Text/AS400Bin/AS400PackedDecimal/AS400ZonedDecimal (DDM F5).
use crate::{
    error::{Error, ErrorKind as E},
    numeric::{Decimal, DecimalType},
    program::names::ObjectName,
    secret::SecretBytes,
};
use std::{fmt, ops::Range};
use ts5250_ebcdic::{codec_for_ccsid, strict::StrictCodec};
use zeroize::Zeroizing;

const MAX_RECORD_REGION: usize = 32_757;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DdmFieldType {
    Character { bytes: u16, ccsid: u32 },
    Int16,
    Int32,
    Int64,
    Decimal(DecimalType),
}

/// One column in declaration order. The record layout validates the complete set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DdmColumn {
    pub field_type: DdmFieldType,
    pub nullable: bool,
}

pub enum DdmFieldValue<'a> {
    Text(&'a str),
    Integer(i64),
    Decimal(&'a Decimal),
    Null,
}
impl fmt::Debug for DdmFieldValue<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DdmFieldValue { redacted }")
    }
}

enum Encoding {
    Text { codec: StrictCodec, space: u8 },
    Int16,
    Int32,
    Int64,
    Decimal(DecimalType),
}

struct ColumnLayout {
    range: Range<usize>,
    encoding: Encoding,
    nullable: bool,
}

/// An immutable, single-format record layout. Offsets follow declaration order.
pub struct DdmRecordLayout {
    format: ObjectName,
    columns: Vec<ColumnLayout>,
    record_bytes: usize,
}

type Result<T> = std::result::Result<T, Error>;

impl DdmRecordLayout {
    /// Admit the fixed region and the mandatory one-byte-per-column indicator map together.
    pub fn new(format: ObjectName, columns: &[DdmColumn]) -> Result<Self> {
        if columns.is_empty() || columns.len() > MAX_RECORD_REGION / 2 {
            return Err(Error::new(E::InvalidLength));
        }
        let mut layouts = Vec::new();
        layouts
            .try_reserve_exact(columns.len())
            .map_err(|_| Error::new(E::AllocationFailed))?;
        let mut record_bytes = 0usize;
        for column in columns {
            let (width, encoding) = match column.field_type {
                DdmFieldType::Character { bytes, ccsid } => {
                    if bytes == 0 {
                        return Err(Error::new(E::InvalidLength));
                    }
                    // StrictCodec also supports formats outside this DDM CHAR contract.
                    codec_for_ccsid(ccsid).map_err(|_| Error::new(E::UnsupportedLevel))?;
                    let codec =
                        StrictCodec::new(ccsid).map_err(|_| Error::new(E::UnsupportedLevel))?;
                    let mut blank = [0_u8; 1];
                    if codec
                        .encode_into(" ", &mut blank)
                        .map_err(|_| Error::new(E::InvalidField))?
                        != 1
                    {
                        return Err(Error::new(E::InvalidField));
                    }
                    (
                        usize::from(bytes),
                        Encoding::Text {
                            codec,
                            space: blank[0],
                        },
                    )
                }
                DdmFieldType::Int16 => (2, Encoding::Int16),
                DdmFieldType::Int32 => (4, Encoding::Int32),
                DdmFieldType::Int64 => (8, Encoding::Int64),
                DdmFieldType::Decimal(encoding) => (
                    encoding.width().map_err(|_| Error::new(E::InvalidField))?,
                    Encoding::Decimal(encoding),
                ),
            };
            let end = record_bytes
                .checked_add(width)
                .filter(|end| *end <= MAX_RECORD_REGION - columns.len())
                .ok_or(Error::new(E::InvalidLength))?;
            layouts.push(ColumnLayout {
                range: record_bytes..end,
                encoding,
                nullable: column.nullable,
            });
            record_bytes = end;
        }
        Ok(Self {
            format,
            columns: layouts,
            record_bytes,
        })
    }

    pub const fn format(&self) -> &ObjectName {
        &self.format
    }

    pub const fn record_bytes(&self) -> usize {
        self.record_bytes
    }

    pub fn column_count(&self) -> usize {
        self.columns.len()
    }

    /// Encode exact values before a file owner can send any bytes.
    pub fn encode(&self, values: &[DdmFieldValue<'_>]) -> Result<DdmRecord<'_>> {
        if values.len() != self.columns.len() {
            return Err(Error::new(E::InvalidLength));
        }
        let indicators = self.indicators(
            values
                .iter()
                .map(|value| matches!(value, DdmFieldValue::Null)),
        )?;
        let mut body = Zeroizing::new(allocate(self.record_bytes, 0)?);
        for (column, value) in self.columns.iter().zip(values) {
            column.encode(value, &mut body[column.range.clone()])?;
        }
        Ok(DdmRecord {
            layout: self,
            body: SecretBytes::new(std::mem::take(&mut *body)),
            indicators,
        })
    }

    /// Admit existing fixed bytes without altering them. NULL rules still apply in declaration order.
    pub fn raw(&self, body: SecretBytes, null_fields: &[bool]) -> Result<DdmRecord<'_>> {
        if body.len() != self.record_bytes || null_fields.len() != self.columns.len() {
            return Err(Error::new(E::InvalidLength));
        }
        Ok(DdmRecord {
            layout: self,
            body,
            indicators: self.indicators(null_fields.iter().copied())?,
        })
    }

    fn indicators(&self, null_fields: impl Iterator<Item = bool>) -> Result<SecretBytes> {
        let mut bytes = Zeroizing::new(allocate(self.columns.len(), 0xf0)?);
        for ((byte, column), is_null) in bytes.iter_mut().zip(&self.columns).zip(null_fields) {
            if is_null {
                if !column.nullable {
                    return Err(Error::new(E::InvalidField));
                }
                *byte = 0xf1;
            }
        }
        Ok(SecretBytes::new(std::mem::take(&mut *bytes)))
    }
}

impl fmt::Debug for DdmRecordLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DdmRecordLayout")
            .field("record_bytes", &self.record_bytes)
            .field("column_count", &self.columns.len())
            .finish_non_exhaustive()
    }
}

/// Validated body and indicators from one immutable layout.
pub struct DdmRecord<'a> {
    layout: &'a DdmRecordLayout,
    body: SecretBytes,
    indicators: SecretBytes,
}

impl<'a> DdmRecord<'a> {
    pub const fn layout(&self) -> &'a DdmRecordLayout {
        self.layout
    }

    pub fn expose_body(&self) -> &[u8] {
        self.body.expose()
    }

    /// Return the 0xf0/0xf1 indicator per column. The member places it inside the wire stride.
    pub fn expose_null_map(&self) -> &[u8] {
        self.indicators.expose()
    }
}
impl fmt::Debug for DdmRecord<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DdmRecord { redacted }")
    }
}

impl ColumnLayout {
    fn encode(&self, value: &DdmFieldValue<'_>, output: &mut [u8]) -> Result<()> {
        match (&self.encoding, value) {
            (Encoding::Text { codec, space }, DdmFieldValue::Text(value)) => {
                output.fill(*space);
                codec
                    .encode_into(value, output)
                    .map_err(|_| Error::new(E::InvalidField))?;
            }
            (Encoding::Int16, DdmFieldValue::Integer(value)) => {
                let value = i16::try_from(*value).map_err(|_| Error::new(E::InvalidField))?;
                output.copy_from_slice(&value.to_be_bytes());
            }
            (Encoding::Int32, DdmFieldValue::Integer(value)) => {
                let value = i32::try_from(*value).map_err(|_| Error::new(E::InvalidField))?;
                output.copy_from_slice(&value.to_be_bytes());
            }
            (Encoding::Int64, DdmFieldValue::Integer(value)) => {
                output.copy_from_slice(&value.to_be_bytes());
            }
            (Encoding::Decimal(encoding), DdmFieldValue::Decimal(value)) => {
                encode_decimal(*encoding, value, output)?;
            }
            (Encoding::Text { space, .. }, DdmFieldValue::Null) => output.fill(*space),
            (Encoding::Decimal(encoding), DdmFieldValue::Null) => {
                encode_decimal(*encoding, &owned_decimal(false, &[0], 0)?, output)?;
            }
            (Encoding::Int16 | Encoding::Int32 | Encoding::Int64, DdmFieldValue::Null) => {
                output.fill(0)
            }
            _ => return Err(Error::new(E::InvalidField)),
        }
        Ok(())
    }
}

fn allocate(width: usize, fill: u8) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(width)
        .map_err(|_| Error::new(E::AllocationFailed))?;
    bytes.resize(width, fill);
    Ok(bytes)
}

fn owned_decimal(negative: bool, digits: &[u8], scale: u8) -> Result<Decimal> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(digits.len())
        .map_err(|_| Error::new(E::AllocationFailed))?;
    bytes.extend_from_slice(digits);
    Decimal::new(negative, bytes, scale).map_err(|_| Error::new(E::InvalidField))
}

fn encode_decimal(encoding: DecimalType, value: &Decimal, output: &mut [u8]) -> Result<()> {
    let scale = match encoding {
        DecimalType::Packed { scale, .. } | DecimalType::Zoned { scale, .. } => scale,
    };
    let excess = usize::from(value.scale().saturating_sub(scale));
    let digits = value.expose_digits();
    let (kept, removed) = digits.split_at(digits.len() - excess);
    if removed.iter().any(|digit| *digit != 0) {
        return Err(Error::new(E::InvalidField));
    }
    // ACS BigDecimal gives zero a positive sign. Only discard decimal digits known to be zero.
    let zero = kept.iter().all(|digit| *digit == 0);
    let adjusted = if excess > 0 || (zero && value.is_negative()) {
        Some(if zero {
            owned_decimal(false, &[0], 0)?
        } else {
            owned_decimal(value.is_negative(), kept, scale)?
        })
    } else {
        None
    };
    encoding
        .encode_into(adjusted.as_ref().unwrap_or(value), output)
        .map_err(|_| Error::new(E::InvalidField))?;
    Ok(())
}

#[cfg(test)]
mod tests;
