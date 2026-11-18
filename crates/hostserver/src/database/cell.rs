//! Pure scalar result classification; ACS JDServerRow/DBExtendedData indicator facts:
//! native-hostserver-database F27/F43/F44.
//! An immutable backing owns its payload lease once; every independently owned view/cell pays its
//! header/entry cost. Typed owners remain separately charged while raw bytes are also retained.
use super::{
    error::{DatabaseErrorKind as ErrorKind, Result},
    limits::{OperationWork, Resource, RetainedLedger, RetentionLease},
    value::{SqlValue, ValueDescriptor},
};
use crate::secret::SecretBytes;
use std::{fmt, mem::size_of, ops::Range, sync::Arc};
use zeroize::Zeroizing;

/// A fixed control-block charge is an accounting model, not allocator metadata or physical RSS.
pub const RAW_ARC_CONTROL_BYTES: usize = 32;
/// Whole frames, expanded replies, and individual rows have distinct physical storage policies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawBackingKind {
    Frame,
    Expanded,
    Row,
}
impl RawBackingKind {
    /// Do not impose a per-row cap on a frame containing several rows.
    fn resource(self) -> Resource {
        match self {
            Self::Frame => Resource::FrameBytes,
            Self::Expanded => Resource::ExpandedBytes,
            Self::Row => Resource::RowBytes,
        }
    }
}
struct Backing {
    bytes: SecretBytes,
    ledger: RetainedLedger,
    kind: RawBackingKind,
    lease: RetentionLease,
}
/// Immutable charged region. No Clone or Arc extraction bypasses per-view header admission.
/// ```compile_fail
/// use ts5250_hostserver::database::cell::RawRegion;
/// fn duplicate(raw: &RawRegion) -> RawRegion { raw.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::cell::RawRegion;
/// fn serialize(raw: &RawRegion) { let _ = serde_json::to_string(raw); }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::cell::RawRegion;
/// fn detached(raw: RawRegion) -> &'static [u8] { raw.expose() }
/// ```
pub struct RawRegion {
    backing: Arc<Backing>,
    range: Range<usize>,
    lease: RetentionLease,
}
/// A sealed allocation under construction keeps its erasing storage ahead of its leases.
/// Network consumers can fill the admitted slice across an await without staging another body.
pub(crate) struct RawRegionBuilder {
    storage: Zeroizing<Vec<u8>>,
    payload_lease: RetentionLease,
    lease: RetentionLease,
    ledger: RetainedLedger,
    kind: RawBackingKind,
}
impl RawRegionBuilder {
    /// Admit requested and actual capacity before any decoder or transport receives a mutable slice.
    pub(crate) fn new(
        kind: RawBackingKind,
        length: usize,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        work.limits().check(kind.resource(), length)?;
        let requested = backing_bytes(length)?;
        let mut payload_lease = ledger.lease(requested, 1)?;
        let lease = ledger.lease(size_of::<RawRegion>(), 1)?;
        charge_work(
            work,
            requested
                .checked_add(size_of::<RawRegion>())
                .ok_or(ErrorKind::Overflow)?,
        )?;
        let mut storage = Zeroizing::new(Vec::new());
        storage
            .try_reserve_exact(length)
            .map_err(|_| ErrorKind::Allocation)?;
        work.limits().check(kind.resource(), storage.capacity())?;
        let additional = storage
            .capacity()
            .checked_sub(length)
            .ok_or(ErrorKind::Internal)?;
        payload_lease.grow(additional)?;
        charge_work(work, additional)?;
        storage.resize(length, 0);
        Ok(Self {
            storage,
            payload_lease,
            lease,
            ledger: ledger.clone(),
            kind,
        })
    }
    /// Borrow fixed admitted storage; callers cannot alter capacity or extract its lease.
    pub(crate) fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.storage
    }
    /// Allow a consumer to apply its tighter value cap before populating the buffer.
    #[cfg(feature = "client")]
    pub(crate) fn backing_capacity(&self) -> usize {
        self.storage.capacity()
    }
    /// Seal a fully populated allocation without copying its contents.
    pub(crate) fn finish(mut self) -> RawRegion {
        let length = self.storage.len();
        let backing = Arc::new(Backing {
            bytes: SecretBytes::new(std::mem::take(&mut *self.storage)),
            ledger: self.ledger,
            kind: self.kind,
            lease: self.payload_lease,
        });
        RawRegion {
            backing,
            range: 0..length,
            lease: self.lease,
        }
    }
}
impl RawRegion {
    /// Consume an existing allocation without copying plaintext; rejected storage is erased too.
    pub fn from_owned(
        kind: RawBackingKind,
        bytes: Vec<u8>,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        let bytes = SecretBytes::new(bytes);
        work.limits()
            .check(kind.resource(), bytes.capacity().max(bytes.len()))?;
        let charge = backing_bytes(bytes.capacity())?;
        charge_work(
            work,
            charge
                .checked_add(size_of::<Self>())
                .ok_or(ErrorKind::Overflow)?,
        )?;
        let payload_lease = ledger.lease(charge, 1)?;
        // On later admission failure this guard erases bytes before releasing their backing charge.
        let length = bytes.len();
        let backing = Backing {
            bytes,
            ledger: ledger.clone(),
            kind,
            lease: payload_lease,
        };
        let lease = ledger.lease(size_of::<Self>(), 1)?;
        let backing = Arc::new(backing);
        Ok(Self {
            backing,
            range: 0..length,
            lease,
        })
    }
    /// Precharge requested storage and headers before allocation/copy, then admit actual capacity.
    /// Transient allocator over-allocation and allocator internals remain outside this logical cap.
    pub fn copy(
        kind: RawBackingKind,
        bytes: &[u8],
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::allocate_with(kind, bytes.len(), ledger, work, |storage, work| {
            charge_work(work, bytes.len())?;
            storage.copy_from_slice(bytes);
            Ok(())
        })
    }
    /// Sealed decoders fill one precharged allocation; no unadmitted plaintext Vec is staged first.
    /// The closure cannot change capacity or detach the lease, and failures erase storage first.
    pub(crate) fn allocate_with(
        kind: RawBackingKind,
        length: usize,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
        fill: impl FnOnce(&mut [u8], &mut OperationWork<'_>) -> Result<()>,
    ) -> Result<Self> {
        let mut builder = RawRegionBuilder::new(kind, length, ledger, work)?;
        fill(builder.as_mut_slice(), work)?;
        Ok(builder.finish())
    }
    /// Create a bounded immutable view, charging the original backing's ledger for every new owner.
    /// Offsets are relative to this region, so nested views cannot escape into sibling fields.
    pub fn slice(
        &self,
        offset: usize,
        length: usize,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        let range = self.checked_view_range(offset, length, Resource::ValueBytes, work)?;
        charge_work(work, size_of::<Self>())?;
        let lease = self.backing.ledger.lease(size_of::<Self>(), 1)?;
        Ok(Self {
            backing: Arc::clone(&self.backing),
            range,
            lease,
        })
    }
    /// Metadata records use their physical backing cap, not the scalar ValueBytes cap.
    /// This is crate-private so scalar callers cannot weaken slice admission.
    pub(crate) fn record_slice(
        &self,
        offset: usize,
        length: usize,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        let range = self.checked_view_range(offset, length, self.backing.kind.resource(), work)?;
        charge_work(work, size_of::<Self>())?;
        let lease = self.backing.ledger.lease(size_of::<Self>(), 1)?;
        Ok(Self {
            backing: Arc::clone(&self.backing),
            range,
            lease,
        })
    }
    /// Every new view retains the complete allocation; its scalar/record extent is a separate cap.
    /// Both paths share this admission so a small CP or empty view cannot conceal a large backing
    /// (20261117-native-hostserver-database/02-wire-formats decisions D63).
    fn checked_view_range(
        &self,
        offset: usize,
        length: usize,
        view_resource: Resource,
        work: &OperationWork<'_>,
    ) -> Result<Range<usize>> {
        let range = self.checked_range(offset, length)?;
        work.limits()
            .check(self.backing.kind.resource(), self.backing.bytes.capacity())?;
        work.limits().check(view_resource, length)?;
        Ok(range)
    }
    /// Borrow the shared domain only for sealed owners that must charge their record indexes.
    pub(crate) fn ledger(&self) -> &RetainedLedger {
        &self.backing.ledger
    }
    /// Sealed consumers recheck the complete shared allocation when the operation policy changes.
    pub(crate) fn backing_capacity(&self) -> usize {
        self.backing.bytes.capacity()
    }
    /// Explicitly borrow raw bytes without implicit Debug/Display or serialization.
    pub fn expose(&self) -> &[u8] {
        &self.backing.bytes.expose()[self.range.clone()]
    }
    /// Inspect the exact region length without copying contents.
    pub fn len(&self) -> usize {
        self.range.end - self.range.start
    }
    /// Inspect whether the region intentionally has zero length; it still owns a charged header.
    pub fn is_empty(&self) -> bool {
        self.range.is_empty()
    }
    /// Inspect the physical policy of the shared allocation.
    pub fn backing_kind(&self) -> RawBackingKind {
        self.backing.kind
    }
    /// Inspect backing and this view's charges, including entry overhead; backing is charged once.
    pub fn charges(&self) -> (u64, u64) {
        (
            self.backing.lease.charged_bytes(),
            self.lease.charged_bytes(),
        )
    }
    /// Check the complete requested span before producing or charging any child owner.
    fn checked_range(&self, offset: usize, length: usize) -> Result<Range<usize>> {
        let end = offset.checked_add(length).ok_or(ErrorKind::Overflow)?;
        if end > self.len() {
            return Err(ErrorKind::InvalidLength.into());
        }
        let start = self
            .range
            .start
            .checked_add(offset)
            .ok_or(ErrorKind::Overflow)?;
        let end = start.checked_add(length).ok_or(ErrorKind::Overflow)?;
        Ok(start..end)
    }
}
/// Count observable backing capacity, its native owner, and the fixed shared-control model.
fn backing_bytes(capacity: usize) -> Result<usize> {
    size_of::<Backing>()
        .checked_add(RAW_ARC_CONTROL_BYTES)
        .and_then(|n| n.checked_add(capacity))
        .ok_or_else(|| ErrorKind::Overflow.into())
}

/// Only fixed metadata for an unsupported scalar: no names, SQL, opaque causes, or wire parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeScalarMetadata {
    sql_type: u16,
    ccsid: u16,
    width: usize,
    precision: i16,
    scale: i16,
}
impl NativeScalarMetadata {
    /// Preserve unknown type/CCSID and signed dimensions; a cell validates width against its raw span.
    pub const fn new(sql_type: u16, ccsid: u16, width: usize, precision: i16, scale: i16) -> Self {
        Self {
            sql_type,
            ccsid,
            width,
            precision,
            scale,
        }
    }
    /// Inspect the uninterpreted native SQL type bits.
    pub const fn sql_type(self) -> u16 {
        self.sql_type
    }
    /// Inspect the unsigned native CCSID.
    pub const fn ccsid(self) -> u16 {
        self.ccsid
    }
    /// Inspect the declared exact field width, not an allocation request.
    pub const fn width(self) -> usize {
        self.width
    }
    /// Inspect signed precision without guessing a supported SQL type.
    pub const fn precision(self) -> i16 {
        self.precision
    }
    /// Inspect signed scale without changing it into unsigned dimensions.
    pub const fn scale(self) -> i16 {
        self.scale
    }
}
/// A later metadata mapper explicitly selects supported conversion or fixed unsupported metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellDescriptor {
    Known(ValueDescriptor),
    Unsupported(NativeScalarMetadata),
}
impl CellDescriptor {
    /// Inspect exact span width for either classification before indicator handling.
    pub const fn width(self) -> usize {
        match self {
            Self::Known(value) => value.width(),
            Self::Unsupported(value) => value.width(),
        }
    }
}
enum CellKind {
    Value(SqlValue),
    Null,
    MappingError,
    Unsupported,
}
/// Sealed result owner: classification changes cannot extract a payload and abandon its charge.
/// Native input NULL is a separate SqlValue contract; a decoder failure is never converted to NULL.
/// ```compile_fail
/// use ts5250_hostserver::database::cell::SqlCell;
/// fn duplicate(cell: &SqlCell) -> SqlCell { cell.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::cell::SqlCell;
/// fn serialize(cell: &SqlCell) { let _ = serde_json::to_string(cell); }
/// ```
pub struct SqlCell {
    kind: CellKind,
    raw: RawRegion,
    descriptor: CellDescriptor,
    column: usize,
    indicator: i16,
    lease: RetentionLease,
}
/// Explicit immutable inspection keeps NULL, mapping errors, and unsupported values distinct.
pub enum CellRef<'a> {
    Value {
        column: usize,
        descriptor: &'a ValueDescriptor,
        value: &'a SqlValue,
        raw: &'a [u8],
    },
    Null {
        column: usize,
        descriptor: &'a CellDescriptor,
        raw: &'a [u8],
    },
    MappingError {
        column: usize,
        descriptor: &'a CellDescriptor,
        raw: &'a [u8],
    },
    Unsupported {
        column: usize,
        descriptor: &'a NativeScalarMetadata,
        raw: &'a [u8],
    },
}
impl SqlCell {
    /// Assemble one prelocated scalar, not a wire row: column is zero-based, offset is region-relative.
    /// Only -1/-2 are special; all other signed indicators retain their original bits and are non-null.
    /// Even NULL/unsupported/mapping spans are fully checked (ACS F44).
    /// Each owner/header is charged conservatively in addition to any embedding container capacity.
    pub fn decode(
        column: usize,
        descriptor: CellDescriptor,
        indicator: i16,
        raw: &RawRegion,
        offset: usize,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::decode_with_column_resource(
            column,
            descriptor,
            indicator,
            raw,
            offset,
            Resource::Columns,
            work,
        )
    }
    /// Result columns and CALL markers share classification, but keep their independent count caps.
    /// This sealed entry cannot substitute a byte resource or weaken the public column contract.
    pub(crate) fn decode_with_column_resource(
        column: usize,
        descriptor: CellDescriptor,
        indicator: i16,
        raw: &RawRegion,
        offset: usize,
        column_resource: Resource,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        if !matches!(column_resource, Resource::Columns | Resource::Markers) {
            return Err(ErrorKind::InvalidInput.into());
        }
        raw.checked_range(offset, descriptor.width())?;
        work.limits()
            .check(Resource::ValueBytes, descriptor.width())?;
        work.limits().check(
            column_resource,
            column.checked_add(1).ok_or(ErrorKind::Overflow)?,
        )?;
        let raw = raw.slice(offset, descriptor.width(), work)?;
        charge_work(work, size_of::<Self>())?;
        let lease = raw.backing.ledger.lease(size_of::<Self>(), 1)?;
        let kind = match indicator {
            -1 => CellKind::Null,
            -2 => CellKind::MappingError,
            _ => match descriptor {
                CellDescriptor::Known(descriptor) => {
                    CellKind::Value(descriptor.decode(raw.expose(), &raw.backing.ledger, work)?)
                }
                CellDescriptor::Unsupported(_) => CellKind::Unsupported,
            },
        };
        Ok(Self {
            kind,
            raw,
            descriptor,
            column,
            indicator,
            lease,
        })
    }
    /// Borrow one closed classification; contents and metadata are never implicitly formatted.
    pub fn expose(&self) -> CellRef<'_> {
        let raw = self.raw.expose();
        match (&self.kind, &self.descriptor) {
            (CellKind::Value(value), CellDescriptor::Known(descriptor)) => CellRef::Value {
                column: self.column,
                descriptor,
                value,
                raw,
            },
            (CellKind::Null, descriptor) => CellRef::Null {
                column: self.column,
                descriptor,
                raw,
            },
            (CellKind::MappingError, descriptor) => CellRef::MappingError {
                column: self.column,
                descriptor,
                raw,
            },
            (CellKind::Unsupported, CellDescriptor::Unsupported(descriptor)) => {
                CellRef::Unsupported {
                    column: self.column,
                    descriptor,
                    raw,
                }
            }
            _ => unreachable!("sealed cell classification"),
        }
    }
    /// Borrow the charged raw owner; making another independently owned view requires admission.
    pub fn raw(&self) -> &RawRegion {
        &self.raw
    }
    /// Inspect the exact original signed output indicator without inventing input binding operations.
    pub const fn indicator(&self) -> i16 {
        self.indicator
    }
    /// Inspect this cell header's conservative charge, separate from raw/view and typed charges.
    pub fn header_charge(&self) -> u64 {
        self.lease.charged_bytes()
    }
}
/// Bounded cell container. Element owners and actual container backing are charged independently.
/// Cells erase/drop before container capacity is credited. No mutable borrow, extraction, or Clone
/// can detach retained cells from this accounting domain.
/// ```compile_fail
/// use ts5250_hostserver::database::cell::SqlCells;
/// fn duplicate(cells: &SqlCells) -> SqlCells { cells.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::cell::SqlCells;
/// fn serialize(cells: &SqlCells) { let _ = serde_json::to_string(cells); }
/// ```
pub struct SqlCells {
    cells: Vec<SqlCell>,
    ledger: RetainedLedger,
    lease: RetentionLease,
}
impl SqlCells {
    /// Precharge element backing plus the native container before reserve; admit actual capacity too.
    pub fn with_capacity(
        capacity: usize,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        let requested = capacity
            .checked_mul(size_of::<SqlCell>())
            .ok_or(ErrorKind::Overflow)?;
        work.limits().check(Resource::Columns, capacity)?;
        let bytes = requested
            .checked_add(size_of::<Self>())
            .ok_or(ErrorKind::Overflow)?;
        let mut lease = ledger.lease(bytes, 1)?;
        charge_work(work, bytes)?;
        let mut cells = Vec::new();
        cells
            .try_reserve_exact(capacity)
            .map_err(|_| ErrorKind::Allocation)?;
        work.limits().check(Resource::Columns, cells.capacity())?;
        let actual = cells
            .capacity()
            .checked_mul(size_of::<SqlCell>())
            .ok_or(ErrorKind::Overflow)?;
        let additional = actual.checked_sub(requested).ok_or(ErrorKind::Internal)?;
        lease.grow(additional)?;
        charge_work(work, additional)?;
        Ok(Self {
            cells,
            ledger: ledger.clone(),
            lease,
        })
    }
    /// Consume one cell in the same retention domain without allocating or changing capacity.
    /// Rejected owned cells drop normally, including their typed/raw owners and leases.
    pub fn push(&mut self, cell: SqlCell, work: &mut OperationWork<'_>) -> Result<()> {
        if !self.ledger.same_domain(&cell.raw.backing.ledger) {
            return Err(ErrorKind::WrongOwner.into());
        }
        if self.cells.len() == self.cells.capacity() {
            return Err(ErrorKind::Limit.into());
        }
        charge_work(work, size_of::<SqlCell>())?;
        self.cells.push(cell);
        Ok(())
    }
    /// Borrow an immutable cell tied to this container's lifetime.
    pub fn get(&self, index: usize) -> Option<&SqlCell> {
        self.cells.get(index)
    }
    /// Inspect the retained element count.
    pub fn len(&self) -> usize {
        self.cells.len()
    }
    /// Inspect whether the container currently owns no cells.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
    /// Inspect admitted element capacity, which cannot grow through push.
    pub fn capacity(&self) -> usize {
        self.cells.capacity()
    }
    /// Inspect container/header charge separately from the independently owned elements.
    pub fn charge(&self) -> u64 {
        self.lease.charged_bytes()
    }
}
macro_rules! redacted { ($($name:ty),*) => { $(
    impl fmt::Debug for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(concat!(stringify!($name), " { redacted }")) } }
    impl fmt::Display for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(concat!(stringify!($name), " { redacted }")) } }
)* }; }
redacted!(RawRegion, SqlCell, SqlCells);
impl fmt::Debug for CellRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CellRef { redacted }")
    }
}
impl fmt::Display for CellRef<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CellRef { redacted }")
    }
}
/// Work uses checked native-width conversion; failed attempts do not refund admitted traversal work.
fn charge_work(work: &mut OperationWork<'_>, bytes: usize) -> Result<()> {
    work.charge(u64::try_from(bytes).map_err(|_| ErrorKind::Overflow)?)
}

#[cfg(test)]
mod allocation_tests {
    use super::*;
    use crate::database::limits::{DatabaseLimits, WorkBudget};
    #[test]
    fn paid_fill_failure_releases_both_backing_and_view_reservations() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let before = ledger.used().unwrap();
        let error = RawRegion::allocate_with(
            RawBackingKind::Expanded,
            128,
            &ledger,
            &mut work,
            |bytes, _| {
                assert_eq!(bytes, &[0; 128]);
                let charged = ledger.used().unwrap();
                assert_eq!(charged.1, before.1 + 2);
                assert!(charged.0 >= before.0 + 128);
                bytes.fill(0xa5);
                Err(ErrorKind::InvalidValue.into())
            },
        )
        .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidValue);
        assert_eq!(ledger.used().unwrap(), before);
    }
}
