//! Exact scalar SQL values preserve numeric bits, text padding, and distinct native payload classes.
//! ACS SQLSmallint/Integer/Bigint/Real/Double/Decimal facts: 20261117-native-hostserver-database F22/F23/F29/F39/F40.
//! Text, Binary, inline LOB, and Boolean raw-conversion facts: the same work F41.
//! numeric owns decimal wire rules; this adapter owns retained values and charges every traversal.
use super::{
    error::{DatabaseErrorKind as ErrorKind, Result},
    limits::{ENTRY_BYTES, OperationWork, Resource, RetainedLedger, RetentionLease},
    temporal::{self, Date, Time, Timestamp},
};
use crate::{
    numeric::{Decimal, DecimalType},
    secret::SecretBytes,
};
mod layout;
use layout::{BytesPlan, Layout, TextPlan};
use std::{fmt, mem::size_of};
use zeroize::Zeroizing;

/// Supported scalar wire classes; unknown wire IDs are never silently converted to another class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarType {
    Signed16,
    Signed32,
    Signed64,
    F32Bits,
    F64Bits,
    Packed,
    Zoned,
    Char,
    Varchar,
    LongVarchar,
    Graphic,
    Vargraphic,
    LongVargraphic,
    Binary,
    Varbinary,
    Boolean,
    Blob,
    Clob,
    Dbclob,
    Date,
    Time,
    Timestamp,
}
impl ScalarType {
    /// ISO temporal classes use an explicit conversion codec, separate from general text.
    fn is_temporal(self) -> bool {
        matches!(self, Self::Date | Self::Time | Self::Timestamp)
    }
    /// Classify textual payloads independently from prefix units and codec choice.
    fn is_text(self) -> bool {
        matches!(
            self,
            Self::Char
                | Self::Varchar
                | Self::LongVarchar
                | Self::Graphic
                | Self::Vargraphic
                | Self::LongVargraphic
                | Self::Clob
                | Self::Dbclob
        )
    }
    /// Binary bit-data fields use Binary/Varbinary after an explicit metadata mapping.
    fn is_binary(self) -> bool {
        matches!(self, Self::Binary | Self::Varbinary | Self::Blob)
    }
}

/// Validated wire dimensions, with signed host metadata retained independently from the native value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueDescriptor {
    scalar_type: ScalarType,
    width: usize,
    precision: i16,
    scale: i16,
    ccsid: Option<u16>,
}
impl ValueDescriptor {
    /// Check exact physical width and decimal dimensions before a buffer is consumed.
    /// Integer/float metadata stays opaque: its precision does not constrain the signed wire bits
    /// and is not inferred from the number of decimal digits needed to print a Rust primitive.
    pub fn new(scalar_type: ScalarType, width: usize, precision: i16, scale: i16) -> Result<Self> {
        Self::build(scalar_type, width, precision, scale, None)
    }
    /// Admit a textual native class with an explicit supported CCSID and physical field width.
    pub fn text(
        scalar_type: ScalarType,
        width: usize,
        precision: i16,
        scale: i16,
        ccsid: u16,
    ) -> Result<Self> {
        if !scalar_type.is_text() {
            return Err(ErrorKind::InvalidInput.into());
        }
        Self::build(scalar_type, width, precision, scale, Some(ccsid))
    }
    /// Admit ISO Date/Time/Timestamp with caller-supplied conversion CCSID and signed metadata.
    /// Date/Time metadata is opaque; Timestamp scale0 uses width19 and scale1..12 width20+scale.
    pub fn temporal(
        scalar_type: ScalarType,
        width: usize,
        precision: i16,
        scale: i16,
        conversion_ccsid: u16,
    ) -> Result<Self> {
        if !scalar_type.is_temporal() {
            return Err(ErrorKind::InvalidInput.into());
        }
        Self::build(scalar_type, width, precision, scale, Some(conversion_ccsid))
    }
    /// Validate a single descriptor without inference from numeric metadata or text contents.
    fn build(
        scalar_type: ScalarType,
        width: usize,
        precision: i16,
        scale: i16,
        ccsid: Option<u16>,
    ) -> Result<Self> {
        if scalar_type.is_temporal() {
            temporal::codec(ccsid.ok_or(ErrorKind::InvalidInput)?)?;
        }
        if scalar_type.is_text() {
            layout::codec(scalar_type, ccsid.ok_or(ErrorKind::InvalidInput)?)?;
            Layout::new(scalar_type).validate(width, ccsid)?;
        } else if scalar_type.is_binary() {
            Layout::new(scalar_type).validate(width, None)?;
        }
        let expected = match scalar_type {
            ScalarType::Char
            | ScalarType::Varchar
            | ScalarType::LongVarchar
            | ScalarType::Graphic
            | ScalarType::Vargraphic
            | ScalarType::LongVargraphic
            | ScalarType::Binary
            | ScalarType::Varbinary
            | ScalarType::Blob
            | ScalarType::Clob
            | ScalarType::Dbclob => width,
            ScalarType::Date | ScalarType::Time => {
                if scalar_type == ScalarType::Date {
                    10
                } else {
                    8
                }
            }
            ScalarType::Timestamp => temporal::timestamp_width(
                u8::try_from(scale).map_err(|_| ErrorKind::InvalidValue)?,
            )?,
            ScalarType::Boolean => 1,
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
            ccsid,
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
    /// Inspect the explicit text or temporal conversion codec, absent for numeric, Boolean and binary.
    pub const fn ccsid(self) -> Option<u16> {
        self.ccsid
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
        self.plan(value, work)?;
        Ok(self.width)
    }
    /// Preflight immutable input; temporal plans erase their bounded formatted ASCII on drop.
    fn plan(self, value: &SqlValue, work: &mut OperationWork<'_>) -> Result<EmitPlan> {
        // NULL has an input indicator, not a fabricated zero-filled scalar field.
        if matches!(&value.kind, Kind::Null) {
            return Err(ErrorKind::InvalidValue.into());
        }
        work.limits().check(Resource::ValueBytes, self.width)?;
        if self.scalar_type.is_temporal() {
            let temporal = match (&value.kind, self.scalar_type) {
                (Kind::Date(date), ScalarType::Date) => temporal::TemporalRef::Date(date),
                (Kind::Time(time), ScalarType::Time) => temporal::TemporalRef::Time(time),
                (Kind::Timestamp(timestamp), ScalarType::Timestamp)
                    if i16::from(timestamp.precision()) == self.scale =>
                {
                    temporal::TemporalRef::Timestamp(timestamp)
                }
                _ => return Err(ErrorKind::InvalidValue.into()),
            };
            return Ok(EmitPlan::Temporal(temporal::Plan::new(
                temporal,
                self.ccsid.expect("temporal descriptor"),
                work,
            )?));
        }
        if self.scalar_type.is_text() {
            let text = match (&value.kind, self.scalar_type) {
                (
                    Kind::Text(text),
                    ScalarType::Char
                    | ScalarType::Varchar
                    | ScalarType::LongVarchar
                    | ScalarType::Graphic
                    | ScalarType::Vargraphic
                    | ScalarType::LongVargraphic,
                )
                | (Kind::Clob(text), ScalarType::Clob)
                | (Kind::Dbclob(text), ScalarType::Dbclob) => text.as_str(),
                _ => return Err(ErrorKind::InvalidValue.into()),
            };
            return Ok(EmitPlan::Text(TextPlan::new(
                self.scalar_type,
                self.width,
                self.ccsid.expect("text descriptor"),
                text,
                work,
            )?));
        }
        if self.scalar_type.is_binary() {
            let bytes = match (&value.kind, self.scalar_type) {
                (Kind::Binary(bytes), ScalarType::Binary | ScalarType::Varbinary)
                | (Kind::Blob(bytes), ScalarType::Blob) => bytes,
                _ => return Err(ErrorKind::InvalidValue.into()),
            };
            charge(work, bytes.len())?;
            return Ok(EmitPlan::Bytes(BytesPlan::new(
                self.scalar_type,
                self.width,
                bytes.len(),
            )?));
        }
        if self.scalar_type == ScalarType::Boolean {
            if !matches!(&value.kind, Kind::Boolean(_)) {
                return Err(ErrorKind::InvalidValue.into());
            }
            charge(work, 1)?;
            return Ok(EmitPlan::Boolean);
        }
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
        Ok(EmitPlan::Numeric)
    }
    /// Complete all validation and work admission before changing any caller output byte.
    /// Binding batches use the same sealed plan to admit every field before their first write.
    pub fn encode_into(
        self,
        value: &SqlValue,
        out: &mut [u8],
        work: &mut OperationWork<'_>,
    ) -> Result<usize> {
        let plan = self.prepare_encode(value, work)?;
        if out.len() < self.width {
            return Err(ErrorKind::OutputTooSmall.into());
        }
        work.charge(plan.emit_work())?;
        plan.emit(&mut out[..self.width]);
        Ok(self.width)
    }
    /// Seal immutable input and all checked emit arithmetic without yet admitting its output work.
    pub(crate) fn prepare_encode<'a>(
        self,
        value: &'a SqlValue,
        work: &mut OperationWork<'_>,
    ) -> Result<ScalarPlan<'a>> {
        let plan = self.plan(value, work)?;
        let amount = match &plan {
            EmitPlan::Temporal(plan) => plan.emit_work(),
            EmitPlan::Text(plan) => u64::try_from(plan.emit_work(
                value.kind.text().expect("validated text kind").len(),
                self.width,
            )?)
            .map_err(|_| ErrorKind::Overflow)?,
            EmitPlan::Bytes(plan) => u64::try_from(plan.emit_work(
                value.kind.bytes().expect("validated binary kind").len(),
                self.width,
            )?)
            .map_err(|_| ErrorKind::Overflow)?,
            EmitPlan::Boolean => 1,
            EmitPlan::Numeric => {
                let amount = match &value.kind {
                    Kind::Decimal(decimal) => decimal
                        .expose_digits()
                        .len()
                        .checked_mul(2)
                        .and_then(|n| n.checked_add(self.width))
                        .and_then(|n| n.checked_add(usize::from(self.precision as u8)))
                        .ok_or(ErrorKind::Overflow)?,
                    _ => self.width,
                };
                u64::try_from(amount).map_err(|_| ErrorKind::Overflow)?
            }
        };
        Ok(ScalarPlan {
            descriptor: self,
            value,
            plan,
            emit_work: amount,
        })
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
        if self.scalar_type.is_temporal() {
            return self.decode_temporal(bytes, ledger, work);
        }
        if self.scalar_type == ScalarType::Boolean {
            let boolean = match bytes[0] {
                0xF0 => false,
                0xF1 => true,
                _ => return Err(ErrorKind::InvalidValue.into()),
            };
            return SqlValue::admit(Kind::Boolean(Zeroizing::new(boolean)), ledger, work);
        }
        if self.scalar_type.is_text() || self.scalar_type.is_binary() {
            let payload = Layout::new(self.scalar_type).payload(bytes)?;
            return self.decode_payload(payload, ledger, work);
        }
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
            _ => unreachable!("handled payload or decimal class"),
        };
        SqlValue::admit(kind, ledger, work)
    }
    /// Validate ISO syntax before allocating timestamp fraction digits or admitting a typed owner.
    fn decode_temporal(
        self,
        bytes: &[u8],
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<SqlValue> {
        let ascii = temporal::decode_ascii(bytes, self.ccsid.expect("temporal descriptor"), work)?;
        let class = match self.scalar_type {
            ScalarType::Date => temporal::Class::Date,
            ScalarType::Time => temporal::Class::Time,
            ScalarType::Timestamp => temporal::Class::Timestamp,
            _ => unreachable!("temporal descriptor"),
        };
        let fraction_precision = if self.scalar_type == ScalarType::Timestamp {
            u8::try_from(self.scale).expect("validated timestamp scale")
        } else {
            0
        };
        let parsed = temporal::parse(&ascii, class, fraction_precision, work)?;
        match parsed {
            temporal::Parsed::Date(date) => SqlValue::admit(Kind::Date(date), ledger, work),
            temporal::Parsed::Time(time) => SqlValue::admit(Kind::Time(time), ledger, work),
            temporal::Parsed::Timestamp {
                date,
                time,
                fraction,
            } => {
                let length = fraction.len();
                let requested = size_of::<SqlValue>()
                    .checked_add(length)
                    .ok_or(ErrorKind::Overflow)?;
                let mut lease = ledger.lease(requested, 1)?;
                charge(work, requested)?;
                let mut digits = Zeroizing::new(Vec::new());
                digits
                    .try_reserve_exact(length)
                    .map_err(|_| ErrorKind::Allocation)?;
                let actual = digits.capacity();
                work.limits().check(Resource::ValueBytes, actual)?;
                let additional = actual.checked_sub(length).ok_or(ErrorKind::Internal)?;
                lease.grow(additional)?;
                charge(work, additional)?;
                charge(work, length.checked_mul(3).ok_or(ErrorKind::Overflow)?)?;
                digits.resize(length, 0);
                for (digit, &byte) in digits.iter_mut().zip(fraction) {
                    *digit = byte - b'0';
                }
                let timestamp = Timestamp::new(date, time, std::mem::take(&mut *digits))?;
                Ok(SqlValue {
                    kind: Kind::Timestamp(timestamp),
                    lease,
                })
            }
        }
    }
    /// Allocate one admitted UTF8/binary payload, keeping original raw bytes under their own lease.
    fn decode_payload(
        self,
        payload: &[u8],
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<SqlValue> {
        let codec = if self.scalar_type.is_text() {
            Some(layout::codec(
                self.scalar_type,
                self.ccsid.expect("text descriptor"),
            )?)
        } else {
            None
        };
        charge(work, payload.len())?;
        let length = if let Some(codec) = codec {
            codec.decoded_len(payload).map_err(layout::text_error)?
        } else {
            payload.len()
        };
        work.limits().check(Resource::ValueBytes, length)?;
        let requested = size_of::<SqlValue>()
            .checked_add(length)
            .ok_or(ErrorKind::Overflow)?;
        let mut lease = ledger.lease(requested, 1)?;
        charge(work, requested)?;
        let mut storage = Zeroizing::new(Vec::new());
        storage
            .try_reserve_exact(length)
            .map_err(|_| ErrorKind::Allocation)?;
        let actual = storage.capacity();
        work.limits().check(Resource::ValueBytes, actual)?;
        let additional = actual.checked_sub(length).ok_or(ErrorKind::Internal)?;
        lease.grow(additional)?;
        charge(work, additional)?;
        let emit = if codec.is_some() {
            payload
                .len()
                .checked_mul(2)
                .and_then(|n| length.checked_mul(2).and_then(|m| n.checked_add(m)))
                .ok_or(ErrorKind::Overflow)?
        } else {
            length
        };
        charge(work, emit)?;
        storage.resize(length, 0);
        let kind = if let Some(codec) = codec {
            codec
                .decode_into(payload, &mut storage)
                .expect("complete validated immutable text payload");
            let text = match String::from_utf8(std::mem::take(&mut *storage)) {
                Ok(text) => Zeroizing::new(text),
                Err(error) => {
                    // Even a violated codec invariant must erase output, never format FromUtf8Error bytes.
                    let _discarded = Zeroizing::new(error.into_bytes());
                    return Err(ErrorKind::Internal.into());
                }
            };
            match self.scalar_type {
                ScalarType::Clob => Kind::Clob(text),
                ScalarType::Dbclob => Kind::Dbclob(text),
                _ => Kind::Text(text),
            }
        } else {
            storage.copy_from_slice(payload);
            let bytes = SecretBytes::new(std::mem::take(&mut *storage));
            if self.scalar_type == ScalarType::Blob {
                Kind::Blob(bytes)
            } else {
                Kind::Binary(bytes)
            }
        };
        Ok(SqlValue { kind, lease })
    }
}
/// This plan borrows an immutable value and exposes no mutable codec state or raw input constructor.
/// Its only consumer must admit the returned work and the whole output span before calling emit.
pub(crate) struct ScalarPlan<'a> {
    descriptor: ValueDescriptor,
    value: &'a SqlValue,
    plan: EmitPlan,
    emit_work: u64,
}
impl ScalarPlan<'_> {
    /// Count only emission: validation traversal was charged when this plan was built.
    pub(crate) const fn emit_work(&self) -> u64 {
        self.emit_work
    }
    /// Recheck physical and retained typed extents when a plan is reused under another policy.
    pub(crate) fn check_current_limits(&self, work: &OperationWork<'_>) -> Result<()> {
        work.limits()
            .check(Resource::ValueBytes, self.descriptor.width)?;
        self.value.check_current_limits(work)
    }
    /// Emit a previously validated exact-width scalar after the caller admits aggregate work.
    pub(crate) fn emit(&self, out: &mut [u8]) {
        debug_assert_eq!(out.len(), self.descriptor.width);
        match &self.plan {
            EmitPlan::Temporal(plan) => plan.emit(out),
            EmitPlan::Text(plan) => plan.emit(self.value.kind.text().expect("sealed text"), out),
            EmitPlan::Bytes(plan) => {
                plan.emit(self.value.kind.bytes().expect("sealed bytes").expose(), out)
            }
            EmitPlan::Boolean => {
                let Kind::Boolean(value) = &self.value.kind else {
                    unreachable!("sealed Boolean")
                };
                out[0] = if **value { 0xf1 } else { 0xf0 };
            }
            EmitPlan::Numeric => match &self.value.kind {
                Kind::I16 { unscaled, .. } => out.copy_from_slice(&unscaled.to_be_bytes()),
                Kind::I32 { unscaled, .. } => out.copy_from_slice(&unscaled.to_be_bytes()),
                Kind::I64 { unscaled, .. } => out.copy_from_slice(&unscaled.to_be_bytes()),
                Kind::F32(bits) => out.copy_from_slice(&bits.to_be_bytes()),
                Kind::F64(bits) => out.copy_from_slice(&bits.to_be_bytes()),
                Kind::Decimal(decimal) => {
                    self.descriptor
                        .decimal_type()
                        .expect("sealed decimal")
                        .encode_into(decimal, out)
                        .expect("validated immutable decimal");
                }
                _ => unreachable!("sealed numeric"),
            },
        }
    }
}

enum EmitPlan {
    Temporal(temporal::Plan),
    Numeric,
    Text(TextPlan),
    Bytes(BytesPlan),
    Boolean,
}

enum Kind {
    Null,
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
    Text(Zeroizing<String>),
    Binary(SecretBytes),
    Boolean(Zeroizing<bool>),
    Blob(SecretBytes),
    Clob(Zeroizing<String>),
    Dbclob(Zeroizing<String>),
    Date(Date),
    Time(Time),
    Timestamp(Timestamp),
}
impl Kind {
    /// Borrow only character payloads, preserving the distinction between ordinary text and LOB classes.
    fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) | Self::Clob(text) | Self::Dbclob(text) => Some(text.as_str()),
            _ => None,
        }
    }
    /// Borrow bytes without pretending BLOB and ordinary Binary have the same SQL type.
    fn bytes(&self) -> Option<&SecretBytes> {
        match self {
            Self::Binary(bytes) | Self::Blob(bytes) => Some(bytes),
            _ => None,
        }
    }
}
/// Secret scalar owner. Payload erasure finishes before its retention lease is released.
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
    Null,
    I16 { unscaled: &'a i16, scale: i16 },
    I32 { unscaled: &'a i32, scale: i16 },
    I64 { unscaled: &'a i64, scale: i16 },
    F32Bits(&'a u32),
    F64Bits(&'a u64),
    Decimal(&'a Decimal),
    Text(&'a str),
    Binary(&'a [u8]),
    Boolean(&'a bool),
    Blob(&'a [u8]),
    Clob(&'a str),
    Dbclob(&'a str),
    Date(&'a Date),
    Time(&'a Time),
    Timestamp(&'a Timestamp),
}
impl SqlValue {
    /// Admit an explicit input NULL; a later bindings producer owns its indicator and nullable checks.
    pub fn null(ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<Self> {
        Self::admit(Kind::Null, ledger, work)
    }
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
    /// Consume UTF8 without implicit numeric/string conversion or normalization.
    pub fn text(
        text: String,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(Kind::Text(Zeroizing::new(text)), ledger, work)
    }
    /// Consume binary bytes, including spare capacity, without text/hex coercion.
    pub fn binary(
        bytes: Vec<u8>,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(Kind::Binary(SecretBytes::new(bytes)), ledger, work)
    }
    /// Admit a Boolean independently from numeric and character values.
    pub fn boolean(
        value: bool,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(Kind::Boolean(Zeroizing::new(value)), ledger, work)
    }
    /// Consume inline BLOB payload bytes with a distinct SQL value class.
    pub fn blob(
        bytes: Vec<u8>,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(Kind::Blob(SecretBytes::new(bytes)), ledger, work)
    }
    /// Consume inline CLOB UTF8 for conversion by an explicit descriptor.
    pub fn clob(
        text: String,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(Kind::Clob(Zeroizing::new(text)), ledger, work)
    }
    /// Consume inline DBCLOB UTF8 without inferring its two-byte host codec.
    pub fn dbclob(
        text: String,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(Kind::Dbclob(Zeroizing::new(text)), ledger, work)
    }
    /// Admit validated Gregorian components with no timezone or string conversion.
    pub fn date(date: Date, ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<Self> {
        Self::admit(Kind::Date(date), ledger, work)
    }
    /// Admit a literal ISO clock including hour24 without normalization.
    pub fn time(time: Time, ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<Self> {
        Self::admit(Kind::Time(time), ledger, work)
    }
    /// Consume a validated timestamp and charge the actual retained fraction capacity.
    pub fn timestamp(
        timestamp: Timestamp,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::admit(Kind::Timestamp(timestamp), ledger, work)
    }
    /// Bind a zeroizing native payload to its charge; rejected owned payloads drop before return.
    fn admit(kind: Kind, ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<Self> {
        let capacity = match &kind {
            Kind::Decimal(decimal) => decimal.storage_capacity(),
            Kind::Timestamp(timestamp) => timestamp.storage_capacity(),
            Kind::Text(text) | Kind::Clob(text) | Kind::Dbclob(text) => text.capacity(),
            Kind::Binary(bytes) | Kind::Blob(bytes) => bytes.capacity(),
            _ => 0,
        };
        let bytes = size_of::<Self>()
            .checked_add(capacity)
            .ok_or(ErrorKind::Overflow)?;
        let logical = match &kind {
            Kind::Null => 0,
            Kind::I16 { .. } => 2,
            Kind::I32 { .. } | Kind::F32(_) => 4,
            Kind::I64 { .. } | Kind::F64(_) => 8,
            Kind::Decimal(decimal) => decimal.expose_digits().len(),
            Kind::Text(text) | Kind::Clob(text) | Kind::Dbclob(text) => text.len(),
            Kind::Binary(bytes) | Kind::Blob(bytes) => bytes.len(),
            Kind::Boolean(_) => 1,
            Kind::Date(_) => 10,
            Kind::Time(_) => 8,
            Kind::Timestamp(timestamp) => temporal::timestamp_width(timestamp.precision())?,
        };
        work.limits()
            .check(Resource::ValueBytes, capacity.max(logical))?;
        charge(work, bytes)?;
        let lease = ledger.lease(bytes, 1)?;
        Ok(Self { kind, lease })
    }
    /// Reuse the same logical/actual-capacity admission model as the native input constructors.
    pub(crate) fn check_current_limits(&self, work: &OperationWork<'_>) -> Result<()> {
        let capacity = match &self.kind {
            Kind::Decimal(decimal) => decimal.storage_capacity(),
            Kind::Timestamp(timestamp) => timestamp.storage_capacity(),
            Kind::Text(text) | Kind::Clob(text) | Kind::Dbclob(text) => text.capacity(),
            Kind::Binary(bytes) | Kind::Blob(bytes) => bytes.capacity(),
            _ => 0,
        };
        let logical = match &self.kind {
            Kind::Null => 0,
            Kind::I16 { .. } => 2,
            Kind::I32 { .. } | Kind::F32(_) => 4,
            Kind::I64 { .. } | Kind::F64(_) => 8,
            Kind::Decimal(decimal) => decimal.expose_digits().len(),
            Kind::Text(text) | Kind::Clob(text) | Kind::Dbclob(text) => text.len(),
            Kind::Binary(bytes) | Kind::Blob(bytes) => bytes.len(),
            Kind::Boolean(_) => 1,
            Kind::Date(_) => 10,
            Kind::Time(_) => 8,
            Kind::Timestamp(timestamp) => temporal::timestamp_width(timestamp.precision())?,
        };
        work.limits()
            .check(Resource::ValueBytes, capacity.max(logical))
    }
    /// Inspect contents only through an explicit immutable borrow.
    pub fn expose(&self) -> ValueRef<'_> {
        match &self.kind {
            Kind::Null => ValueRef::Null,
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
            Kind::Text(text) => ValueRef::Text(text.as_str()),
            Kind::Binary(bytes) => ValueRef::Binary(bytes.expose()),
            Kind::Boolean(value) => ValueRef::Boolean(value),
            Kind::Blob(bytes) => ValueRef::Blob(bytes.expose()),
            Kind::Clob(text) => ValueRef::Clob(text.as_str()),
            Kind::Dbclob(text) => ValueRef::Dbclob(text.as_str()),
            Kind::Date(date) => ValueRef::Date(date),
            Kind::Time(time) => ValueRef::Time(time),
            Kind::Timestamp(timestamp) => ValueRef::Timestamp(timestamp),
        }
    }
    /// Inspect the owner's retained payload plus inline region, excluding per-entry overhead.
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
