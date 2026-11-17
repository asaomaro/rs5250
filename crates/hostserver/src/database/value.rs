//! Exact numeric SQL values keep unscaled integers and float bits instead of formatting/coercing them.
//! ACS SQLSmallint/Integer/Bigint/Real/Double/Decimal facts: 20261117-native-hostserver-database F22/F23/F29/F39/F40.
//! numeric owns decimal wire rules; this adapter owns retained values and charges every traversal.
use super::{
    error::{DatabaseErrorKind as ErrorKind, Result},
    limits::{ENTRY_BYTES, OperationWork, Resource, RetainedLedger, RetentionLease},
};
use crate::numeric::{Decimal, DecimalType};
use std::{fmt, mem::size_of};
use zeroize::Zeroizing;

/// Numeric wire classes only; unknown wire type IDs are not converted to integers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarType {
    Signed16,
    Signed32,
    Signed64,
    F32Bits,
    F64Bits,
    Packed,
    Zoned,
}

/// Validated wire dimensions, with signed host metadata retained independently from the native value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueDescriptor {
    scalar_type: ScalarType,
    width: usize,
    precision: i16,
    scale: i16,
}
impl ValueDescriptor {
    /// Check exact physical width and decimal dimensions before a buffer is consumed.
    /// Integer/float metadata stays opaque: its precision does not constrain the signed wire bits
    /// and is not inferred from the number of decimal digits needed to print a Rust primitive.
    pub fn new(scalar_type: ScalarType, width: usize, precision: i16, scale: i16) -> Result<Self> {
        let expected = match scalar_type {
            ScalarType::Signed16 => 2,
            ScalarType::Signed32 | ScalarType::F32Bits => 4,
            ScalarType::Signed64 | ScalarType::F64Bits => 8,
            ScalarType::Packed | ScalarType::Zoned => {
                let digits = u8::try_from(precision).map_err(|_| ErrorKind::InvalidValue)?;
                let decimal_scale = u8::try_from(scale).map_err(|_| ErrorKind::InvalidValue)?;
                let kind = if scalar_type == ScalarType::Packed {
                    DecimalType::Packed {
                        digits,
                        scale: decimal_scale,
                    }
                } else {
                    DecimalType::Zoned {
                        digits,
                        scale: decimal_scale,
                    }
                };
                kind.width()?
            }
        };
        if width != expected {
            return Err(ErrorKind::InvalidLength.into());
        }
        Ok(Self {
            scalar_type,
            width,
            precision,
            scale,
        })
    }
    /// Inspect the native numeric wire class.
    pub const fn scalar_type(self) -> ScalarType {
        self.scalar_type
    }
    /// Inspect the complete physical value region.
    pub const fn width(self) -> usize {
        self.width
    }
    /// Inspect metadata precision, including integer/float metadata not used for bit conversion.
    pub const fn precision(self) -> i16 {
        self.precision
    }
    /// Inspect signed metadata scale; integer values must carry the same scale without arithmetic.
    /// Float scale is retained here but does not participate in raw-bit conversion.
    pub const fn scale(self) -> i16 {
        self.scale
    }
    /// Select the shared wire kernel for decimal classes only; construction already bounded
    /// these dimensions before narrowing, while signed integer/float metadata never enters this path.
    fn decimal_type(self) -> Option<DecimalType> {
        match self.scalar_type {
            ScalarType::Packed => Some(DecimalType::Packed {
                digits: self.precision as u8,
                scale: self.scale as u8,
            }),
            ScalarType::Zoned => Some(DecimalType::Zoned {
                digits: self.precision as u8,
                scale: self.scale as u8,
            }),
            _ => None,
        }
    }
    /// Validate type, exact scale, and representability; count work before traversing digits.
    pub fn encoded_len(self, value: &SqlValue, work: &mut OperationWork<'_>) -> Result<usize> {
        work.limits().check(Resource::ValueBytes, self.width)?;
        let scan = match &value.kind {
            Kind::Decimal(d) => d.expose_digits().len(),
            _ => self.width,
        };
        charge(work, scan)?;
        match (&value.kind, self.scalar_type) {
            (Kind::I16 { scale, .. }, ScalarType::Signed16)
            | (Kind::I32 { scale, .. }, ScalarType::Signed32)
            | (Kind::I64 { scale, .. }, ScalarType::Signed64)
                if *scale == self.scale => {}
            (Kind::F32(_), ScalarType::F32Bits) | (Kind::F64(_), ScalarType::F64Bits) => {}
            (Kind::Decimal(decimal), ScalarType::Packed | ScalarType::Zoned) => {
                self.decimal_type()
                    .expect("decimal class")
                    .encoded_len(decimal)?;
            }
            _ => return Err(ErrorKind::InvalidValue.into()),
        }
        Ok(self.width)
    }
    /// Complete all validation and work admission before writing any byte, including on short output.
    /// No allocation/retention is needed for caller-owned output; its unused tail is preserved.
    pub fn encode_into(
        self,
        value: &SqlValue,
        out: &mut [u8],
        work: &mut OperationWork<'_>,
    ) -> Result<usize> {
        let width = self.encoded_len(value, work)?;
        if out.len() < width {
            return Err(ErrorKind::OutputTooSmall.into());
        }
        // The kernel traverses shape twice, fills the physical region, then emits declared digits.
        let emit_work = match &value.kind {
            Kind::Decimal(decimal) => decimal
                .expose_digits()
                .len()
                .checked_mul(2)
                .and_then(|n| n.checked_add(width))
                .and_then(|n| n.checked_add(usize::from(self.precision as u8)))
                .ok_or(ErrorKind::Overflow)?,
            _ => width,
        };
        charge(work, emit_work)?;
        let out = &mut out[..width];
        match &value.kind {
            Kind::I16 { unscaled, .. } => out.copy_from_slice(&unscaled.to_be_bytes()),
            Kind::I32 { unscaled, .. } => out.copy_from_slice(&unscaled.to_be_bytes()),
            Kind::I64 { unscaled, .. } => out.copy_from_slice(&unscaled.to_be_bytes()),
            Kind::F32(bits) => out.copy_from_slice(&bits.to_be_bytes()),
            Kind::F64(bits) => out.copy_from_slice(&bits.to_be_bytes()),
            Kind::Decimal(decimal) => {
                self.decimal_type()
                    .expect("validated decimal class")
                    .encode_into(decimal, out)?;
            }
        }
        Ok(width)
    }
    /// Decode exactly one field without taking ownership of raw bytes or silently copying a raw frame.
    /// A retained raw backing remains independently charged by its original owner.
    /// Work charges conservatively cover input/digit traversals, initialization, and actual capacity.
    /// ValueBytes bounds both the physical field and retained decimal digit backing separately.
    pub fn decode(
        self,
        bytes: &[u8],
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<SqlValue> {
        work.limits().check(Resource::ValueBytes, self.width)?;
        if bytes.len() != self.width {
            return Err(ErrorKind::InvalidLength.into());
        }
        charge(work, bytes.len())?;
        if let Some(kind) = self.decimal_type() {
            charge(work, usize::from(self.precision as u8))?;
            let digits = kind.decoded_len(bytes)?;
            let requested = size_of::<SqlValue>()
                .checked_add(digits)
                .ok_or(ErrorKind::Overflow)?;
            let mut lease = ledger.lease(requested, 1)?;
            charge(work, requested)?;
            let mut storage = Zeroizing::new(Vec::new());
            storage
                .try_reserve_exact(digits)
                .map_err(|_| ErrorKind::Allocation)?;
            let actual = storage.capacity();
            work.limits().check(Resource::ValueBytes, actual)?;
            let additional = actual.checked_sub(digits).ok_or(ErrorKind::Internal)?;
            lease.grow(additional)?;
            charge(work, additional)?;
            // decode_into validates and emits; Decimal::new validates the emitted owned digits once more.
            let digit_work = digits.checked_mul(3).ok_or(ErrorKind::Overflow)?;
            charge(
                work,
                bytes
                    .len()
                    .checked_add(digit_work)
                    .ok_or(ErrorKind::Overflow)?,
            )?;
            storage.resize(digits, 0);
            let negative = kind.decode_into(bytes, &mut storage)?;
            let decimal = Decimal::new(negative, std::mem::take(&mut *storage), self.scale as u8)?;
            return Ok(SqlValue {
                kind: Kind::Decimal(decimal),
                lease,
            });
        }
        let kind = match self.scalar_type {
            ScalarType::Signed16 => Kind::I16 {
                unscaled: Zeroizing::new(i16::from_be_bytes(
                    bytes.try_into().expect("descriptor width"),
                )),
                scale: self.scale,
            },
            ScalarType::Signed32 => Kind::I32 {
                unscaled: Zeroizing::new(i32::from_be_bytes(
                    bytes.try_into().expect("descriptor width"),
                )),
                scale: self.scale,
            },
            ScalarType::Signed64 => Kind::I64 {
                unscaled: Zeroizing::new(i64::from_be_bytes(
                    bytes.try_into().expect("descriptor width"),
                )),
                scale: self.scale,
            },
            ScalarType::F32Bits => Kind::F32(Zeroizing::new(u32::from_be_bytes(
                bytes.try_into().expect("descriptor width"),
            ))),
            ScalarType::F64Bits => Kind::F64(Zeroizing::new(u64::from_be_bytes(
                bytes.try_into().expect("descriptor width"),
            ))),
            ScalarType::Packed | ScalarType::Zoned => unreachable!("handled decimal kernel"),
        };
        SqlValue::admit(kind, ledger, work)
    }
}

enum Kind {
    I16 {
        unscaled: Zeroizing<i16>,
        scale: i16,
    },
    I32 {
        unscaled: Zeroizing<i32>,
        scale: i16,
    },
    I64 {
        unscaled: Zeroizing<i64>,
        scale: i16,
    },
    F32(Zeroizing<u32>),
    F64(Zeroizing<u64>),
    Decimal(Decimal),
}
/// Secret numeric owner. Payload erasure finishes before its retention lease is released.
/// No Clone, Serialize, mutable borrow, or extraction can separate payload lifetime from its charge.
/// ```compile_fail
/// use ts5250_hostserver::database::value::SqlValue;
/// fn duplicate(value: &SqlValue) { let copy = value.clone(); let _: SqlValue = copy; }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::value::SqlValue;
/// fn serialize(value: &SqlValue) { let _ = serde_json::to_string(value); }
/// ```
pub struct SqlValue {
    kind: Kind,
    lease: RetentionLease,
}
/// Explicit immutable inspection. Borrowing does not promise to erase a caller's later copies.
pub enum ValueRef<'a> {
    I16 { unscaled: &'a i16, scale: i16 },
    I32 { unscaled: &'a i32, scale: i16 },
    I64 { unscaled: &'a i64, scale: i16 },
    F32Bits(&'a u32),
    F64Bits(&'a u64),
    Decimal(&'a Decimal),
}
impl SqlValue {
    /// Admit one exact signed16 value without applying metadata scale to its bits.
    pub fn signed16(
        unscaled: i16,
        scale: i16,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(
            Kind::I16 {
                unscaled: Zeroizing::new(unscaled),
                scale,
            },
            ledger,
            work,
        )
    }
    /// Admit one exact signed32 value without applying metadata scale to its bits.
    pub fn signed32(
        unscaled: i32,
        scale: i16,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(
            Kind::I32 {
                unscaled: Zeroizing::new(unscaled),
                scale,
            },
            ledger,
            work,
        )
    }
    /// Admit one exact signed64 value without applying metadata scale to its bits.
    pub fn signed64(
        unscaled: i64,
        scale: i16,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(
            Kind::I64 {
                unscaled: Zeroizing::new(unscaled),
                scale,
            },
            ledger,
            work,
        )
    }
    /// Retain float32 bits, including NaN payloads and signed zero, without float arithmetic.
    pub fn f32_bits(
        bits: u32,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(Kind::F32(Zeroizing::new(bits)), ledger, work)
    }
    /// Retain float64 bits, including NaN payloads and signed zero, without float arithmetic.
    pub fn f64_bits(
        bits: u64,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(Kind::F64(Zeroizing::new(bits)), ledger, work)
    }
    /// Consume already validated exact digits and charge their actual backing capacity, not precision.
    pub fn decimal(
        decimal: Decimal,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(Kind::Decimal(decimal), ledger, work)
    }
    /// Bind a zeroizing native payload to its charge; rejected owned payloads drop before return.
    fn admit(kind: Kind, ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<Self> {
        let capacity = match &kind {
            Kind::Decimal(decimal) => decimal.storage_capacity(),
            _ => 0,
        };
        let bytes = size_of::<Self>()
            .checked_add(capacity)
            .ok_or(ErrorKind::Overflow)?;
        let logical = match &kind {
            Kind::I16 { .. } => 2,
            Kind::I32 { .. } | Kind::F32(_) => 4,
            Kind::I64 { .. } | Kind::F64(_) => 8,
            Kind::Decimal(decimal) => decimal.expose_digits().len(),
        };
        work.limits()
            .check(Resource::ValueBytes, capacity.max(logical))?;
        charge(work, bytes)?;
        let lease = ledger.lease(bytes, 1)?;
        Ok(Self { kind, lease })
    }
    /// Inspect numeric contents only through an explicit immutable borrow.
    pub fn expose(&self) -> ValueRef<'_> {
        match &self.kind {
            Kind::I16 { unscaled, scale } => ValueRef::I16 {
                unscaled,
                scale: *scale,
            },
            Kind::I32 { unscaled, scale } => ValueRef::I32 {
                unscaled,
                scale: *scale,
            },
            Kind::I64 { unscaled, scale } => ValueRef::I64 {
                unscaled,
                scale: *scale,
            },
            Kind::F32(bits) => ValueRef::F32Bits(bits),
            Kind::F64(bits) => ValueRef::F64Bits(bits),
            Kind::Decimal(decimal) => ValueRef::Decimal(decimal),
        }
    }
    /// Inspect the numeric owner's retained payload plus inline region, excluding per-entry overhead.
    pub fn retained_bytes(&self) -> usize {
        usize::try_from(self.lease.charged_bytes() - ENTRY_BYTES).expect("admitted native size")
    }
}
impl fmt::Debug for SqlValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SqlValue { redacted }")
    }
}
impl fmt::Display for SqlValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SqlValue { redacted }")
    }
}
impl fmt::Debug for ValueRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ValueRef { redacted }")
    }
}
impl fmt::Display for ValueRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ValueRef { redacted }")
    }
}
/// Checked conversion keeps native-width work accounting honest on every supported target.
fn charge(work: &mut OperationWork<'_>, amount: usize) -> Result<()> {
    work.charge(u64::try_from(amount).map_err(|_| ErrorKind::Overflow)?)
}
