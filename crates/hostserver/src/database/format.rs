//! Metadata owns physical layout; scalar conversion remains owned by value/cell.
//! ACS DBOriginalDataFormat/DBExtendedDataFormat/DBSuperExtendedDataFormat,
//! DBColumnDescriptorsDataFormat and SQLDataFactory facts:
//! 20261117-native-hostserver-database/research.md F52;
//! its 02-wire-formats/decisions.md D33/D34 define the native ownership and metadata-alias policy.
//! Names borrow charged raw backing; parsing never creates a decoded String or a remote LOC capability.
use super::{
    cell::{CellDescriptor, NativeScalarMetadata, RawRegion},
    error::{DatabaseErrorKind as Kind, Result},
    limits::{OperationWork, Resource, RetainedLedger, RetentionLease},
    wire::ReplyEnvelope,
};
use std::{fmt, mem::size_of, ops::Range};
macro_rules! redacted { ($($ty:ty),*) => { $(
    impl fmt::Debug for $ty { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL metadata { redacted }") } }
    impl fmt::Display for $ty { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL metadata { redacted }") } }
)* }; }
mod mapping;
mod parse;
mod supplemental;
mod text;
pub use text::MetadataTextRef;

/// Fixed descriptor families; package SQLDA is deliberately outside this enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatShape {
    Original,
    Extended,
    Super,
}
/// Reply CP context, independent of a field's opaque parameter-type byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescriptorRole {
    Columns,
    Markers,
}
/// Only marker-role descriptors interpret the native direction byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerDirection {
    Input,
    Output,
    InputOutput,
    Unsupported(u8),
}
/// Conversion settings are explicit; raw Super header bytes do not select global date formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporalPolicy {
    Iso,
    Unsupported,
}
/// Server conversion is supplied by the conversation, never guessed from a failed codec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetadataContext {
    pub server_ccsid: u16,
    pub temporal: TemporalPolicy,
}
/// LOC metadata describes wire storage only; no handle or remote authority is contained here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocatorKind {
    Blob,
    Clob,
    Dbclob,
}
/// Public classification contains no locator handle or hidden conversion fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldClass {
    Scalar(CellDescriptor),
    Locator(LocatorKind),
    Array,
}

#[derive(Clone)]
struct TextIndex {
    code_point: Option<u16>,
    raw: Range<usize>,
    text: Option<Range<usize>>,
    encoding: text::Encoding,
}

/// One immutable, fully checked physical field, with raw and effective metadata kept separately.
pub struct ColumnDescriptor {
    native: NativeScalarMetadata,
    offset: usize,
    parameter_type: u8,
    description_word: u16,
    flags: Option<u32>,
    class: FieldClass,
    locator_hint: Option<i32>,
    locator_maximum: Option<i32>,
    texts: PaidVec<TextIndex>,
}
impl ColumnDescriptor {
    /// Preserve original type bits, unsigned CCSID and signed precision/scale.
    pub const fn native(&self) -> NativeScalarMetadata {
        self.native
    }
    /// Inspect the full physical span's row-relative offset, not its decoded text length.
    pub const fn data_offset(&self) -> usize {
        self.offset
    }
    /// Inspect the physical width, including any scalar length prefix.
    pub const fn width(&self) -> usize {
        self.native.width()
    }
    /// Nullable is solely the low native SQL-type bit.
    pub const fn nullable(&self) -> bool {
        self.native.sql_type() & 1 != 0
    }
    /// Preserve the field description word without using it as a parser stride.
    pub const fn description_word(&self) -> u16 {
        self.description_word
    }
    /// Preserve the same byte as opaque metadata when this is a result column.
    pub const fn parameter_type_raw(&self) -> u8 {
        self.parameter_type
    }
    /// Preserve every Super flag bit without using XML bits to reclassify unrelated types.
    pub const fn flags_raw(&self) -> Option<u32> {
        self.flags
    }
    /// Inspect bounded scalar/locator/array classification without acquiring a remote capability.
    pub const fn class(&self) -> FieldClass {
        self.class
    }
    /// Private row/binding/LOB consumers receive only metadata, never a public locator token.
    #[allow(dead_code)]
    pub(crate) fn locator_metadata(&self) -> Option<LocatorMetadata> {
        let FieldClass::Locator(kind) = self.class else {
            return None;
        };
        Some(LocatorMetadata {
            kind,
            ccsid: self.native.ccsid(),
            hint: self.locator_hint,
            maximum: self.locator_maximum,
        })
    }
}
#[allow(dead_code)]
#[derive(PartialEq, Eq)]
pub(crate) struct LocatorMetadata {
    pub(crate) kind: LocatorKind,
    pub(crate) ccsid: u16,
    pub(crate) hint: Option<i32>,
    pub(crate) maximum: Option<i32>,
}

/// A valid descriptor header differs from an empty NoData CP and from CP absence.
/// ```compile_fail
/// use ts5250_hostserver::database::format::DescriptorSet;
/// fn duplicate(set: &DescriptorSet) -> DescriptorSet { set.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::format::DescriptorSet;
/// fn serialize(set: &DescriptorSet) { let _ = serde_json::to_string(set); }
/// ```
pub struct DescriptorSet {
    raw: RawRegion,
    shape: FormatShape,
    role: DescriptorRole,
    token: i32,
    stride: usize,
    physical_width: usize,
    fixed_end: usize,
    context: MetadataContext,
    backing_policy: BackingPolicy,
    fields: PaidVec<ColumnDescriptor>,
    _lease: RetentionLease,
}
impl DescriptorSet {
    /// Inspect the independently dispatched family.
    pub const fn shape(&self) -> FormatShape {
        self.shape
    }
    /// Inspect whether these descriptors describe columns or parameter markers.
    pub const fn role(&self) -> DescriptorRole {
        self.role
    }
    /// Explicitly inspect the original format token, which is absent for NoData.
    pub const fn token(&self) -> i32 {
        self.token
    }
    /// Inspect the exact declared physical record stride, including any unused tail.
    pub const fn record_stride(&self) -> usize {
        self.stride
    }
    /// Inspect total declared physical field widths without dropping record padding.
    pub const fn physical_width(&self) -> usize {
        self.physical_width
    }
    /// Inspect the field count of this present, valid header.
    pub fn len(&self) -> usize {
        self.fields.items.len()
    }
    /// A present valid count-zero format is distinct from NoData.
    pub fn is_empty(&self) -> bool {
        self.fields.items.is_empty()
    }
    /// Borrow one descriptor by zero-based ordinal.
    pub fn field(&self, column: usize) -> Option<&ColumnDescriptor> {
        self.fields.items.get(column)
    }
    /// Marker direction is never inferred for result-column descriptors.
    pub fn marker_direction(&self, column: usize) -> Option<MarkerDirection> {
        if self.role != DescriptorRole::Markers {
            return None;
        }
        self.field(column).map(|field| match field.parameter_type {
            0xf0 => MarkerDirection::Input,
            0xf1 => MarkerDirection::Output,
            0xf2 => MarkerDirection::InputOutput,
            value => MarkerDirection::Unsupported(value),
        })
    }
    /// Reject arrays before a fixed-offset row or binding consumer uses this set.
    pub fn check_scalar_row(&self, work: &mut OperationWork<'_>) -> Result<()> {
        self.check_current_limits(work)?;
        charge(work, self.len())?;
        if self
            .fields
            .items
            .iter()
            .any(|field| field.class == FieldClass::Array)
        {
            return Err(Kind::UnsupportedType.into());
        }
        Ok(())
    }
    /// Borrow complete metadata bytes, including unknown fixed/variable data and trailing bytes.
    pub fn raw(&self) -> &RawRegion {
        &self.raw
    }
    /// Borrow bytes after the fixed field table; nested information is indexed without copying it.
    pub fn variable_and_tail_raw(&self) -> &[u8] {
        &self.raw.expose()[self.fixed_end..]
    }
    /// Preserve Super date/time format/separator bytes without pretending they apply to every query.
    pub fn temporal_header_raw(&self) -> Option<&[u8]> {
        (self.shape == FormatShape::Super).then(|| &self.raw.expose()[8..12])
    }
    /// Count names/UDT names/unknown nested CPs, retaining duplicates in wire order.
    pub fn text_record_count(&self, column: usize) -> Option<usize> {
        self.field(column).map(|field| field.texts.items.len())
    }
    /// Borrow one fixed name or nested record; unknown nested records have no fabricated text.
    pub fn text_record(&self, column: usize, index: usize) -> Option<MetadataTextRef<'_>> {
        let entry = self.field(column)?.texts.items.get(index)?;
        Some(text::view(
            self.raw.expose(),
            entry,
            self.context.server_ccsid,
            self.raw.backing_kind(),
        ))
    }
    /// Recheck physical field and record policy under a stricter operation policy, including LOC width.
    pub fn check_current_limits(&self, work: &mut OperationWork<'_>) -> Result<()> {
        self.backing_policy.check(work)?;
        work.limits().check(Resource::RowBytes, self.stride)?;
        work.limits()
            .check(role_resource(self.role), self.fields.items.capacity())?;
        charge(work, self.len())?;
        let mut metadata = self.fields.items.capacity();
        for field in &self.fields.items {
            metadata = metadata
                .checked_add(field.texts.items.capacity())
                .ok_or(Kind::Overflow)?;
            if field.class != FieldClass::Array {
                work.limits().check(Resource::ValueBytes, field.width())?;
            }
        }
        work.limits().check(Resource::MetadataFields, metadata)?;
        Ok(())
    }
}

enum MetadataRecord {
    Format {
        shape: FormatShape,
        role: DescriptorRole,
        set: Option<DescriptorSet>,
        raw: Option<RawRegion>,
    },
    Supplemental(supplemental::SupplementalSet),
    UnsupportedPackage {
        raw: RawRegion,
    },
}
/// Ordered metadata reply owner; unrelated data/diagnostics/unknown CPs stay in the full envelope.
/// ```compile_fail
/// use ts5250_hostserver::database::format::MetadataReply;
/// fn duplicate(reply: &MetadataReply) -> MetadataReply { reply.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::format::MetadataReply;
/// fn serialize(reply: &MetadataReply) { let _ = serde_json::to_string(reply); }
/// ```
pub struct MetadataReply {
    envelope: ReplyEnvelope,
    records: PaidVec<MetadataRecord>,
    _lease: RetentionLease,
}
/// Explicit views preserve NoData, count-zero, package metadata and supplemental records separately.
pub enum MetadataRecordRef<'a> {
    NoData {
        shape: FormatShape,
        role: DescriptorRole,
        raw: &'a RawRegion,
    },
    Descriptors(&'a DescriptorSet),
    Supplemental(supplemental::SupplementalRef<'a>),
    UnsupportedPackage {
        raw: &'a RawRegion,
    },
}
pub use supplemental::{SupplementalColumnRef, SupplementalRef};
impl MetadataReply {
    /// Validate all structural ranges before mapping scalar types or returning any descriptor.
    pub fn parse(
        envelope: ReplyEnvelope,
        context: MetadataContext,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        envelope.check_current_limits(work)?;
        let backing_policy = BackingPolicy::new(&envelope);
        let mut totals = parse::Totals::default();
        charge(work, envelope.parameter_count())?;
        for cp in envelope.parameters() {
            parse::validate(cp.code_point(), cp.expose(), &mut totals, work)?;
        }
        totals.check(work)?;
        let mut records = PaidVec::new(totals.records, envelope.raw().ledger(), work)?;
        // Aggregate limits include actual allocator capacities, not only native declared counts.
        let mut actual = totals;
        actual.extra(records.items.capacity() - actual.records, None, work)?;
        let lease = owner_lease::<Self>(envelope.raw().ledger(), work)?;
        charge(work, envelope.parameter_count())?;
        for (index, cp) in envelope.parameters().enumerate() {
            let code = cp.code_point();
            if !parse::is_metadata(code) {
                continue;
            }
            let raw = envelope
                .retain_parameter(index, work)?
                .ok_or(Kind::Internal)?;
            let record = if let Some((shape, role)) = parse::dispatch(code) {
                if raw.is_empty() {
                    MetadataRecord::Format {
                        shape,
                        role,
                        set: None,
                        raw: Some(raw),
                    }
                } else {
                    let set =
                        parse::build(raw, shape, role, context, backing_policy, &mut actual, work)?;
                    MetadataRecord::Format {
                        shape,
                        role,
                        set: Some(set),
                        raw: None,
                    }
                }
            } else if code == 0x3811 {
                MetadataRecord::Supplemental(supplemental::build(
                    raw,
                    context,
                    backing_policy,
                    &mut actual,
                    work,
                )?)
            } else {
                MetadataRecord::UnsupportedPackage { raw }
            };
            records.items.push(record);
        }
        actual.check(work)?;
        Ok(Self {
            envelope,
            records,
            _lease: lease,
        })
    }
    /// Borrow all original CPs so diagnostics/data/unknowns are never discarded by this consumer.
    pub fn envelope(&self) -> &ReplyEnvelope {
        &self.envelope
    }
    /// Count ordered metadata CPs including NoData and unsupported package information.
    pub fn record_count(&self) -> usize {
        self.records.items.len()
    }
    /// Borrow one metadata CP by wire order, never a code-point-keyed last-wins lookup.
    pub fn record(&self, index: usize) -> Option<MetadataRecordRef<'_>> {
        self.records.items.get(index).map(|record| match record {
            MetadataRecord::Format { set: Some(set), .. } => MetadataRecordRef::Descriptors(set),
            MetadataRecord::Format {
                shape,
                role,
                raw: Some(raw),
                ..
            } => MetadataRecordRef::NoData {
                shape: *shape,
                role: *role,
                raw,
            },
            MetadataRecord::Supplemental(set) => MetadataRecordRef::Supplemental(set.borrow()),
            MetadataRecord::UnsupportedPackage { raw } => {
                MetadataRecordRef::UnsupportedPackage { raw }
            }
            _ => unreachable!("sealed metadata shape"),
        })
    }
    /// Inspect the owner and actual top-level index charge, excluding nested owners and backing.
    pub fn metadata_charge(&self) -> u64 {
        self.records.lease.charged_bytes() + self._lease.charged_bytes()
    }
    /// Recheck both backings and aggregate metadata capacities under the caller's current policy.
    pub fn check_current_limits(&self, work: &mut OperationWork<'_>) -> Result<()> {
        self.envelope.check_current_limits(work)?;
        let mut totals = parse::Totals::default();
        totals.extra(self.records.items.capacity(), None, work)?;
        charge(work, self.records.items.len())?;
        for record in &self.records.items {
            match record {
                MetadataRecord::Format { set: Some(set), .. } => {
                    set.check_current_limits(work)?;
                    totals.extra(set.fields.items.capacity(), Some(set.role), work)?;
                    for field in &set.fields.items {
                        totals.extra(field.texts.items.capacity(), None, work)?;
                    }
                }
                MetadataRecord::Supplemental(set) => set.check_current_limits(&mut totals, work)?,
                _ => {}
            }
        }
        totals.check(work)
    }
}

struct PaidVec<T> {
    items: Vec<T>,
    lease: RetentionLease,
}
#[derive(Clone, Copy)]
struct BackingPolicy {
    physical: Resource,
    physical_capacity: usize,
    expanded_capacity: Option<usize>,
    logical_codepoints: usize,
}
impl BackingPolicy {
    /// A set is only borrowed from its reply; this immutable snapshot rechecks full retained frames.
    fn new(envelope: &ReplyEnvelope) -> Self {
        Self {
            physical: physical_resource(envelope.raw().backing_kind()),
            physical_capacity: envelope.raw().backing_capacity(),
            expanded_capacity: (envelope.logical_raw().backing_kind()
                == super::cell::RawBackingKind::Expanded)
                .then(|| envelope.logical_raw().backing_capacity()),
            logical_codepoints: envelope.index_capacity(),
        }
    }
    fn check(self, work: &OperationWork<'_>) -> Result<()> {
        work.limits().check(self.physical, self.physical_capacity)?;
        if let Some(capacity) = self.expanded_capacity {
            work.limits().check(Resource::ExpandedBytes, capacity)?;
        }
        work.limits()
            .check(Resource::LogicalCodepoints, self.logical_codepoints)?;
        Ok(())
    }
}
impl<T> PaidVec<T> {
    /// Precharge native headers and requested capacity, then admit allocator excess before use.
    fn new(count: usize, ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<Self> {
        work.limits().check(Resource::MetadataFields, count)?;
        let requested = count.checked_mul(size_of::<T>()).ok_or(Kind::Overflow)?;
        let bytes = requested
            .checked_add(size_of::<Self>())
            .ok_or(Kind::Overflow)?;
        let mut lease = ledger.lease(bytes, 1)?;
        charge(work, bytes)?;
        let mut items = Vec::new();
        items
            .try_reserve_exact(count)
            .map_err(|_| Kind::Allocation)?;
        work.limits()
            .check(Resource::MetadataFields, items.capacity())?;
        let extra = items
            .capacity()
            .checked_sub(count)
            .and_then(|n| n.checked_mul(size_of::<T>()))
            .ok_or(Kind::Overflow)?;
        lease.grow(extra)?;
        charge(work, extra)?;
        Ok(Self { items, lease })
    }
}
/// Work is monotonic even when a later owner admission or mapping fails.
fn charge(work: &mut OperationWork<'_>, count: usize) -> Result<()> {
    work.charge(u64::try_from(count).map_err(|_| Kind::Overflow)?)
}
fn role_resource(role: DescriptorRole) -> Resource {
    match role {
        DescriptorRole::Columns => Resource::Columns,
        DescriptorRole::Markers => Resource::Markers,
    }
}
fn physical_resource(kind: super::cell::RawBackingKind) -> Resource {
    match kind {
        super::cell::RawBackingKind::Frame => Resource::FrameBytes,
        super::cell::RawBackingKind::Expanded => Resource::ExpandedBytes,
        super::cell::RawBackingKind::Row => Resource::RowBytes,
    }
}
/// Charge inline native state as well as the separately admitted vectors/raw views it embeds.
fn owner_lease<T>(ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<RetentionLease> {
    charge(work, size_of::<T>())?;
    ledger.lease(size_of::<T>(), 1)
}
redacted!(
    ColumnDescriptor,
    DescriptorSet,
    MetadataReply,
    MetadataRecordRef<'_>
);

#[cfg(test)]
mod accounting_tests {
    use super::*;
    use crate::database::limits::{DatabaseLimits, ENTRY_BYTES, WorkBudget};
    #[test]
    fn native_index_actual_capacity_and_header_are_charged_until_drop() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let before = ledger.used().unwrap();
        let index = PaidVec::<u64>::new(3, &ledger, &mut work).unwrap();
        let native = size_of::<PaidVec<u64>>() + index.items.capacity() * size_of::<u64>();
        assert_eq!(
            index.lease.charged_bytes(),
            u64::try_from(native).unwrap() + ENTRY_BYTES
        );
        assert_eq!(
            ledger.used().unwrap(),
            (
                before.0 + u64::try_from(native).unwrap() + ENTRY_BYTES,
                before.1 + 1
            )
        );
        drop(index);
        assert_eq!(ledger.used().unwrap(), before);
    }
}
