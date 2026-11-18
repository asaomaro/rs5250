//! Pure LOB wire facts: ACS JDLobLocator::getLength/retrieveData/writeData/free,
//! DBSQLRequestDS LOB setters, DBBaseRequestDS byte-array overload, DBBaseReplyDS::parse,
//! DBLobData::overlay/getLength/adjustForGraphic; 20261117-native-hostserver-database/research.md F60,
//! that work's 02-wire-formats/decisions.md D58. No remote locator authority or completion inference lives here.
use super::{
    cell::{RawBackingKind, RawRegion},
    error::{DatabaseErrorKind as Kind, Result},
    format::DescriptorRole,
    limits::{OperationWork, Resource, RetainedLedger, RetentionLease},
    request::StatementTarget,
    wire::{OwnedRequest, ReplyEnvelope, RequestFields, RequestPlan},
};
use std::{fmt, mem::size_of};

/// Wire dimensions are explicit; GraphicUnits means two bytes, without selecting a codec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobUnit {
    Bytes,
    GraphicUnits,
}
impl LobUnit {
    fn multiplier(self) -> u64 {
        match self {
            Self::Bytes => 1,
            Self::GraphicUnits => 2,
        }
    }
}

/// A unit-tagged length. Large reported totals do not allocate storage or consume chunk quota.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LobLength {
    unit: LobUnit,
    units: u64,
}
impl LobLength {
    /// Validate byte arithmetic independently of the signed32 request-field restriction.
    pub fn new(unit: LobUnit, units: u64) -> Result<Self> {
        units.checked_mul(unit.multiplier()).ok_or(Kind::Overflow)?;
        Ok(Self { unit, units })
    }
    /// Inspect the caller-selected wire unit.
    pub const fn unit(self) -> LobUnit {
        self.unit
    }
    /// Inspect the number of wire units, without a scalar or chunk allocation cap.
    pub const fn units(self) -> u64 {
        self.units
    }
    /// Convert the admitted dimension to bytes.
    pub fn bytes(self) -> u64 {
        self.units * self.unit.multiplier()
    }
}

/// A unit-tagged offset, distinct from a length to prevent argument interchange.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LobOffset(LobLength);
impl LobOffset {
    /// Check byte arithmetic; request construction separately narrows to signed32.
    pub fn new(unit: LobUnit, units: u64) -> Result<Self> {
        Ok(Self(LobLength::new(unit, units)?))
    }
    /// Inspect the wire unit.
    pub const fn unit(self) -> LobUnit {
        self.0.unit
    }
    /// Inspect the wire offset.
    pub const fn units(self) -> u64 {
        self.0.units
    }
    /// Inspect the checked byte offset.
    pub fn bytes(self) -> u64 {
        self.0.bytes()
    }
}

/// A checked same-unit range. Its end need not fit the individual signed32 request fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LobRange {
    offset: LobOffset,
    count: LobLength,
    end: LobOffset,
}
impl LobRange {
    /// Reject mixed dimensions and overflow before any wire or allocation work.
    pub fn new(offset: LobOffset, count: LobLength) -> Result<Self> {
        if offset.unit() != count.unit() {
            return Err(Kind::InvalidInput.into());
        }
        let end = offset
            .units()
            .checked_add(count.units())
            .ok_or(Kind::Overflow)?;
        Ok(Self {
            offset,
            count,
            end: LobOffset::new(offset.unit(), end)?,
        })
    }
    /// Borrow the beginning of the range.
    pub const fn offset(self) -> LobOffset {
        self.offset
    }
    /// Inspect the requested unit count.
    pub const fn count(self) -> LobLength {
        self.count
    }
    /// Inspect the checked exclusive end without imposing an invented host maximum.
    pub const fn end(self) -> LobOffset {
        self.end
    }
}

/// Paid, zeroizing contiguous write payload, including its six-byte CP381d prefix.
/// ```compile_fail
/// use ts5250_hostserver::database::lob::WriteChunk;
/// fn duplicate(chunk: &WriteChunk) -> WriteChunk { chunk.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::lob::WriteChunk;
/// fn serialize(chunk: &WriteChunk) { let _ = serde_json::to_string(chunk); }
/// ```
pub struct WriteChunk {
    raw: RawRegion,
    length: LobLength,
    lease: RetentionLease,
}
impl WriteChunk {
    /// Copy the admitted body once into its final prefixed owner; never retain caller excess.
    pub fn new(
        unit: LobUnit,
        body: &[u8],
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        work.limits().check(Resource::ChunkBytes, body.len())?;
        if unit == LobUnit::GraphicUnits && !body.len().is_multiple_of(2) {
            return Err(Kind::InvalidLength.into());
        }
        let bytes = i32::try_from(body.len()).map_err(|_| Kind::Overflow)?;
        let length = LobLength::new(
            unit,
            u64::try_from(body.len()).map_err(|_| Kind::Overflow)? / unit.multiplier(),
        )?;
        let full = body.len().checked_add(6).ok_or(Kind::Overflow)?;
        work.limits().check(Resource::FrameBytes, full)?;
        let lease = ledger.lease(size_of::<Self>(), 1)?;
        charge(work, size_of::<Self>())?;
        let raw =
            RawRegion::allocate_with(RawBackingKind::Frame, full, ledger, work, |out, work| {
                charge(work, full)?;
                out[..2].copy_from_slice(&[0xff, 0xff]);
                out[2..6].copy_from_slice(&bytes.to_be_bytes());
                out[6..].copy_from_slice(body);
                Ok(())
            })?;
        work.limits().check(
            Resource::ChunkBytes,
            raw.backing_capacity()
                .checked_sub(6)
                .ok_or(Kind::Internal)?,
        )?;
        Ok(Self { raw, length, lease })
    }
    /// Inspect the checked unit count without exposing payload contents.
    pub const fn length(&self) -> LobLength {
        self.length
    }
    /// Explicitly borrow only the body.
    pub fn body(&self) -> &[u8] {
        &self.raw.expose()[6..]
    }
    /// Explicitly borrow the complete CP381d payload, including FFFF and byte length.
    pub fn payload(&self) -> &[u8] {
        self.raw.expose()
    }
    /// Inspect the actual retained allocation, including the prefix.
    pub fn storage_capacity(&self) -> usize {
        self.raw.backing_capacity()
    }
    /// Inspect this wrapper's charge separately from the underlying RawRegion charges.
    pub fn header_charge(&self) -> u64 {
        self.lease.charged_bytes()
    }
    /// Revalidate the retained backing under the current policy before constructing a request.
    pub fn check_current_limits(&self, work: &OperationWork<'_>) -> Result<()> {
        work.limits()
            .check(Resource::FrameBytes, self.raw.backing_capacity())?;
        work.limits().check(
            Resource::ChunkBytes,
            self.raw
                .backing_capacity()
                .checked_sub(6)
                .ok_or(Kind::Internal)?,
        )?;
        Ok(())
    }
}

// Only the later registry may lend this signed handle. A public integer-to-locator constructor
// would bypass statement/result/slot/generation authority (D58).
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) struct LobTarget<'a> {
    pub(crate) statement: StatementTarget,
    pub(crate) handle: &'a i32,
    pub(crate) column: Option<(DescriptorRole, usize)>,
}
#[allow(dead_code)]
pub(crate) enum LobOperation<'a> {
    Length(LobUnit),
    Read(LobRange),
    Write {
        offset: LobOffset,
        chunk: &'a WriteChunk,
        truncate: bool,
    },
    Free,
}
#[allow(dead_code)]
pub(crate) struct LobRequest<'a> {
    target: LobTarget<'a>,
    operation: LobOperation<'a>,
}
#[allow(dead_code)]
impl<'a> LobRequest<'a> {
    /// Validate every borrowed dimension and current capability-independent policy.
    pub(crate) fn new(
        target: LobTarget<'a>,
        operation: LobOperation<'a>,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        let request = Self { target, operation };
        request.encoded_len(work)?;
        Ok(request)
    }
    /// Count without allocating a temporary joined CP381d payload.
    pub(crate) fn encoded_len(&self, work: &mut OperationWork<'_>) -> Result<usize> {
        self.with_plan(work, |plan, work| plan.encoded_len(work))
    }
    /// All validation and work admission happen before the shared atomic emitter writes.
    pub(crate) fn encode_into(
        &self,
        out: &mut [u8],
        work: &mut OperationWork<'_>,
    ) -> Result<usize> {
        self.with_plan(work, |plan, work| plan.encode_into(out, work))
    }
    /// Retain an independent paid frame while a borrowed WriteChunk remains charged.
    pub(crate) fn encode_owned(
        &self,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<OwnedRequest> {
        self.with_plan(work, |plan, work| plan.encode_owned(ledger, work))
    }
    fn with_plan<T>(
        &self,
        work: &mut OperationWork<'_>,
        f: impl FnOnce(&RequestPlan<'_>, &mut OperationWork<'_>) -> Result<T>,
    ) -> Result<T> {
        charge(
            work,
            size_of::<Self>()
                .checked_add(size_of::<[(u16, &[u8]); 7]>())
                .ok_or(Kind::Overflow)?,
        )?;
        let uses_column = matches!(
            self.operation,
            LobOperation::Length(_) | LobOperation::Read(_)
        );
        let column = if let Some((role, ordinal)) = self.target.column.filter(|_| uses_column) {
            let value = ordinal.checked_add(1).ok_or(Kind::Overflow)?;
            work.limits().check(
                match role {
                    DescriptorRole::Columns => Resource::Columns,
                    DescriptorRole::Markers => Resource::Markers,
                },
                value,
            )?;
            Some(
                i32::try_from(value)
                    .map_err(|_| Kind::Overflow)?
                    .to_be_bytes(),
            )
        } else {
            None
        };
        let handle = self.target.handle.to_be_bytes();
        let mut size = [0; 4];
        let mut offset = [0; 4];
        let no_compression = [0xf0];
        let current_length = [0xf1];
        let mut truncate = [0xf1];
        let mut parameters: [(u16, &[u8]); 7] = [(0, &[]); 7];
        let (function_id, bitmap, count) = match &self.operation {
            LobOperation::Free => {
                parameters[0] = (0x3818, &handle);
                (0x1819, 0x80000000, 1)
            }
            operation => {
                let (range, chunk) = match operation {
                    LobOperation::Length(unit) => (
                        LobRange::new(LobOffset::new(*unit, 0)?, LobLength::new(*unit, 0)?)?,
                        None,
                    ),
                    LobOperation::Read(range) => {
                        let bytes =
                            usize::try_from(range.count.bytes()).map_err(|_| Kind::Overflow)?;
                        work.limits().check(Resource::ChunkBytes, bytes)?;
                        (*range, None)
                    }
                    LobOperation::Write {
                        offset,
                        chunk,
                        truncate: flag,
                    } => {
                        chunk.check_current_limits(work)?;
                        truncate[0] = if *flag { 0xf0 } else { 0xf1 };
                        (LobRange::new(*offset, chunk.length())?, Some(*chunk))
                    }
                    LobOperation::Free => unreachable!(),
                };
                size.copy_from_slice(
                    &i32::try_from(range.count.units())
                        .map_err(|_| Kind::Overflow)?
                        .to_be_bytes(),
                );
                offset.copy_from_slice(
                    &i32::try_from(range.offset.units())
                        .map_err(|_| Kind::Overflow)?
                        .to_be_bytes(),
                );
                let (start, id) = if chunk.is_some() {
                    parameters[0] = (0x3822, &truncate);
                    (1, 0x1817)
                } else {
                    (0, 0x1816)
                };
                parameters[start] = (0x3818, &handle);
                parameters[start + 1] = (0x3819, &size);
                parameters[start + 2] = (0x381a, &offset);
                parameters[start + 3] = (0x381b, &no_compression);
                let count = if let Some(chunk) = chunk {
                    parameters[start + 4] = (0x381d, chunk.payload());
                    6
                } else {
                    parameters[4] = (0x3821, &current_length);
                    if let Some(column) = &column {
                        parameters[5] = (0x3828, column);
                        6
                    } else {
                        5
                    }
                };
                (id, 0x84000000, count)
            }
        };
        let fields = RequestFields {
            instance: self.target.statement.instance,
            rpb: self.target.statement.handle.get(),
            function_id,
            bitmap,
            ..RequestFields::default()
        };
        let plan = RequestPlan::new(fields, &parameters[..count], work)?;
        f(&plan, work)
    }
}

#[derive(Clone, Copy)]
enum Shape {
    Other,
    EmptyData,
    Data {
        prefix: u16,
        units: u64,
        bytes: usize,
    },
    Length {
        selector: u16,
        units: u64,
        end: usize,
    },
    UnsupportedLength {
        selector: u16,
    },
}
struct RecordIndex {
    shape: Shape,
}

/// Complete ordered LOB reply; host codes and other CPs remain in the original envelope.
/// ```compile_fail
/// use ts5250_hostserver::database::lob::LobReply;
/// fn duplicate(reply: &LobReply) -> LobReply { reply.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::lob::LobReply;
/// fn serialize(reply: &LobReply) { let _ = serde_json::to_string(reply); }
/// ```
pub struct LobReply {
    envelope: ReplyEnvelope,
    records: Vec<RecordIndex>,
    unit: LobUnit,
    lease: RetentionLease,
}
impl LobReply {
    /// Validate every known structure before allocating the same-ledger ordered index.
    pub fn parse(
        envelope: ReplyEnvelope,
        unit: LobUnit,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        envelope.check_current_limits(work)?;
        charge(work, envelope.parameter_count())?;
        for cp in envelope.parameters() {
            validate(cp.code_point(), cp.expose(), unit, work)?;
        }
        let count = envelope.parameter_count();
        work.limits().check(Resource::LogicalCodepoints, count)?;
        let requested = count
            .checked_mul(size_of::<RecordIndex>())
            .ok_or(Kind::Overflow)?;
        let total = requested
            .checked_add(size_of::<Self>())
            .ok_or(Kind::Overflow)?;
        let mut lease = envelope.raw().ledger().lease(total, 1)?;
        charge(work, total)?;
        let mut records = Vec::new();
        records
            .try_reserve_exact(count)
            .map_err(|_| Kind::Allocation)?;
        work.limits()
            .check(Resource::LogicalCodepoints, records.capacity())?;
        let actual = records
            .capacity()
            .checked_mul(size_of::<RecordIndex>())
            .ok_or(Kind::Overflow)?;
        let extra = actual.checked_sub(requested).ok_or(Kind::Internal)?;
        lease.grow(extra)?;
        charge(work, extra)?;
        charge(work, count)?;
        for cp in envelope.parameters() {
            records.push(RecordIndex {
                shape: validate(cp.code_point(), cp.expose(), unit, work)?,
            });
        }
        Ok(Self {
            envelope,
            records,
            unit,
            lease,
        })
    }
    /// Preserve all host diagnostics and opaque parameters without implying an acknowledgement.
    pub fn envelope(&self) -> &ReplyEnvelope {
        &self.envelope
    }
    /// Count all CPs, including unknown entries and duplicates, in their wire order.
    pub fn record_count(&self) -> usize {
        self.records.len()
    }
    /// Borrow explicit raw/body/tail spans only while this paid owner remains alive.
    pub fn record(&self, index: usize) -> Option<LobRecordRef<'_>> {
        let item = self.records.get(index)?;
        let cp = self.envelope.parameter(index)?;
        Some(LobRecordRef {
            code_point: cp.code_point(),
            raw: cp.expose(),
            shape: item.shape,
            unit: self.unit,
        })
    }
    /// Recheck both whole envelope allocations, both indexes and every actual data extent.
    pub fn check_current_limits(&self, work: &mut OperationWork<'_>) -> Result<()> {
        self.envelope.check_current_limits(work)?;
        work.limits()
            .check(Resource::LogicalCodepoints, self.records.capacity())?;
        charge(work, self.records.len())?;
        for item in &self.records {
            if let Shape::Data { bytes, .. } = item.shape {
                work.limits().check(Resource::ChunkBytes, bytes)?;
            }
        }
        Ok(())
    }
    /// Inspect requested-plus-actual index and wrapper retention, excluding the envelope.
    pub fn metadata_charge(&self) -> u64 {
        self.lease.charged_bytes()
    }
}

/// Explicit interpretation of one CP, keeping absence, empty DATA and declared zero distinct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobRecordKind {
    Other,
    EmptyData,
    Data,
    CurrentLength,
    UnsupportedLength,
}
/// Borrowed redacted record. Payloads are available only through explicit accessors.
/// ```compile_fail
/// use ts5250_hostserver::database::lob::LobReply;
/// fn detach(reply: LobReply) -> &'static [u8] { reply.record(0).unwrap().raw() }
/// ```
pub struct LobRecordRef<'a> {
    code_point: u16,
    raw: &'a [u8],
    shape: Shape,
    unit: LobUnit,
}
impl<'a> LobRecordRef<'a> {
    /// Inspect the original code point, including unrelated entries.
    pub const fn code_point(&self) -> u16 {
        self.code_point
    }
    /// Inspect shape without implicitly formatting external data.
    pub fn kind(&self) -> LobRecordKind {
        match self.shape {
            Shape::Other => LobRecordKind::Other,
            Shape::EmptyData => LobRecordKind::EmptyData,
            Shape::Data { .. } => LobRecordKind::Data,
            Shape::Length { .. } => LobRecordKind::CurrentLength,
            Shape::UnsupportedLength { .. } => LobRecordKind::UnsupportedLength,
        }
    }
    /// Explicitly borrow the complete payload, including any tail.
    pub const fn raw(&self) -> &'a [u8] {
        self.raw
    }
    /// Inspect the opaque DATA prefix without assigning it a validity or compression meaning.
    pub fn data_prefix(&self) -> Option<u16> {
        if let Shape::Data { prefix, .. } = self.shape {
            Some(prefix)
        } else {
            None
        }
    }
    /// Inspect a known DATA count or current total length in the externally selected unit.
    pub fn length(&self) -> Option<LobLength> {
        match self.shape {
            Shape::Data { units, .. } | Shape::Length { units, .. } => Some(LobLength {
                unit: self.unit,
                units,
            }),
            _ => None,
        }
    }
    /// Inspect the exact current-length selector, including unsupported values.
    pub fn length_selector(&self) -> Option<u16> {
        match self.shape {
            Shape::Length { selector, .. } | Shape::UnsupportedLength { selector } => {
                Some(selector)
            }
            _ => None,
        }
    }
    /// Borrow only a fully validated DATA body.
    pub fn body(&self) -> Option<&'a [u8]> {
        if let Shape::Data { bytes, .. } = self.shape {
            Some(&self.raw[6..6 + bytes])
        } else {
            None
        }
    }
    /// Borrow uninterpreted bytes after a known DATA or length prefix/body.
    pub fn tail(&self) -> Option<&'a [u8]> {
        match self.shape {
            Shape::Data { bytes, .. } => Some(&self.raw[6 + bytes..]),
            Shape::Length { end, .. } => Some(&self.raw[end..]),
            _ => None,
        }
    }
}

fn validate(cp: u16, raw: &[u8], unit: LobUnit, work: &mut OperationWork<'_>) -> Result<Shape> {
    // Each pass is charged even when a later known structure rejects the whole reply (D58).
    let inspected = match cp {
        0x380f => raw.len().min(6),
        0x3810 => raw.len().min(10),
        _ => 0,
    };
    charge(work, inspected)?;
    match cp {
        0x380f if raw.is_empty() => Ok(Shape::EmptyData),
        0x380f => {
            if raw.len() < 6 {
                return Err(Kind::InvalidLength.into());
            }
            let declared = i32::from_be_bytes(raw[2..6].try_into().map_err(|_| Kind::Internal)?);
            let units = u64::try_from(declared).map_err(|_| Kind::InvalidLength)?;
            let dimension = LobLength::new(unit, units)?;
            let bytes = usize::try_from(dimension.bytes()).map_err(|_| Kind::Overflow)?;
            let end = bytes.checked_add(6).ok_or(Kind::Overflow)?;
            if end > raw.len() {
                return Err(Kind::InvalidLength.into());
            }
            work.limits().check(Resource::ChunkBytes, bytes)?;
            Ok(Shape::Data {
                prefix: u16::from_be_bytes([raw[0], raw[1]]),
                units,
                bytes,
            })
        }
        0x3810 => {
            if raw.len() < 2 {
                return Err(Kind::InvalidLength.into());
            }
            let selector = u16::from_be_bytes([raw[0], raw[1]]);
            let (signed, end) = match selector {
                0 => (0, 2),
                4 => {
                    if raw.len() < 6 {
                        return Err(Kind::InvalidLength.into());
                    }
                    (
                        i64::from(i32::from_be_bytes(
                            raw[2..6].try_into().map_err(|_| Kind::Internal)?,
                        )),
                        6,
                    )
                }
                8 => {
                    if raw.len() < 10 {
                        return Err(Kind::InvalidLength.into());
                    }
                    (
                        i64::from_be_bytes(raw[2..10].try_into().map_err(|_| Kind::Internal)?),
                        10,
                    )
                }
                _ => return Ok(Shape::UnsupportedLength { selector }),
            };
            let units = u64::try_from(signed).map_err(|_| Kind::InvalidLength)?;
            LobLength::new(unit, units)?;
            Ok(Shape::Length {
                selector,
                units,
                end,
            })
        }
        _ => Ok(Shape::Other),
    }
}
fn charge(work: &mut OperationWork<'_>, bytes: usize) -> Result<()> {
    work.charge(u64::try_from(bytes).map_err(|_| Kind::Overflow)?)
}
macro_rules! redacted {
    ($($ty:ty),+ $(,)?) => { $(
        impl fmt::Debug for $ty { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(concat!(stringify!($ty), "([REDACTED])")) } }
        impl fmt::Display for $ty { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { fmt::Debug::fmt(self, f) } }
    )+ };
}
redacted!(WriteChunk, LobReply, LobRecordRef<'_>);

#[cfg(test)]
#[path = "lob/tests.rs"]
mod tests;
