//! Fixed row layout and scalar conversion cooperate without sharing mutable metadata or remote state.
//! ACS DBOriginalData/DBExtendedData/JDServerRow facts are recorded in parent work
//! 20261117-native-hostserver-database/research.md F54 and child 02-wire-formats/decisions.md D41.
//! One full envelope preserves diagnostics, EOF and unknown CPs; every row/cell borrows its paid raw
//! backing. A private LOC is only a wire value until the client registers its remote ownership.
use super::{
    cell::{CellRef, NativeScalarMetadata, RawRegion, SqlCell},
    error::{DatabaseErrorKind as Kind, Result},
    format::{DescriptorRole, DescriptorSet, FieldClass, LocatorKind, LocatorMetadata},
    limits::{OperationWork, Resource, RetainedLedger, RetentionLease},
    value::{SqlValue, ValueRef},
    wire::ReplyEnvelope,
};
use std::{fmt, mem::size_of, ops::Range};
use zeroize::Zeroizing;

/// DATA families are independent of Original/Extended/Super descriptor families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowShape {
    Original,
    Extended,
}
/// A known fetch terminal hint never decides whether its accompanying rows should be kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalHint {
    More,
    End,
    CursorClosed,
    Unclassified,
}
/// NULL and mapping errors never produce a usable private LOC handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocatorState {
    Null,
    MappingError,
    Value,
}

/// Private output interpretation flag; never a wire direction or public locator capability.
pub(crate) const OUTPUT_UNSUPPORTED: u8 = 0x80;

struct LayoutField {
    native: NativeScalarMetadata,
    offset: usize,
    class: FieldClass,
    locator: Option<LocatorMetadata>,
}
struct DataBlock {
    raw: RawRegion,
    shape: RowShape,
    header: Option<RowHeader>,
    rows: Range<usize>,
    _lease: RetentionLease,
}
#[derive(Clone, Copy)]
struct RowHeader {
    token: i32,
    count: usize,
    columns: usize,
    indicator_step: usize,
    stride: usize,
    header_length: usize,
    data_start: usize,
    end: usize,
}
struct DecodedRow {
    raw: RawRegion,
    block: usize,
    indicators: Range<usize>,
    cells: PaidVec<DecodedCell>,
    _lease: RetentionLease,
}
enum DecodedCell {
    Scalar(SqlCell),
    Locator(WireLocator),
}

/// A private wire LOC has no public constructor, numeric getter, ownership or network operation.
#[allow(dead_code)]
pub(crate) struct WireLocator {
    raw: RawRegion,
    column: usize,
    indicator: i16,
    handle: Option<Zeroizing<i32>>,
    _lease: RetentionLease,
}
#[allow(dead_code)]
impl WireLocator {
    /// Preserve all thirty-two host bits; positivity is not an observed wire requirement.
    pub(crate) fn handle(&self) -> Option<&i32> {
        self.handle.as_deref()
    }
    pub(crate) const fn column(&self) -> usize {
        self.column
    }
    pub(crate) const fn indicator(&self) -> i16 {
        self.indicator
    }
}
/// Only the later client registry can turn a non-null LOC wire value into remote authority.
#[allow(dead_code)]
pub(crate) enum DecodedCellRef<'a> {
    Scalar(&'a SqlCell),
    Locator {
        locator: &'a WireLocator,
        metadata: &'a LocatorMetadata,
    },
}

/// An owned typed batch permits the caller to retain rows while the next fetch proceeds.
/// No metadata borrow or name copy is retained; the fixed copied layout has its own ledger charge.
/// ```compile_fail
/// use ts5250_hostserver::database::row::RowBatch;
/// fn duplicate(batch: &RowBatch) -> RowBatch { batch.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::row::RowBatch;
/// fn serialize(batch: &RowBatch) { let _ = serde_json::to_string(batch); }
/// ```
pub struct RowBatch {
    envelope: ReplyEnvelope,
    layout: PaidVec<LayoutField>,
    blocks: PaidVec<DataBlock>,
    rows: PaidVec<DecodedRow>,
    role: DescriptorRole,
    _lease: RetentionLease,
}
/// Borrow one DATA CP without conflating an empty CP and a present count-zero header.
pub struct RowBlockRef<'a> {
    batch: &'a RowBatch,
    block: &'a DataBlock,
}
/// Borrow one decoded row by zero-based ordinal; no row or cell can escape its batch lifetime.
pub struct RowRef<'a> {
    batch: &'a RowBatch,
    row: &'a DecodedRow,
}
/// Scalar values reuse SqlCell. LOC classification exposes no numeric handle or remote token.
pub enum RowCellRef<'a> {
    Scalar(&'a SqlCell),
    Locator {
        column: usize,
        kind: LocatorKind,
        native: &'a NativeScalarMetadata,
        indicator: i16,
        state: LocatorState,
        raw: &'a [u8],
    },
}

impl RowBatch {
    /// Validate every header/indicator/data span before admitting rows or allocating typed output.
    /// Metadata is explicitly copied into this envelope's ledger; source ledger identity is not a
    /// remote identity check. The client registry owns that separate responsibility.
    pub fn parse(
        envelope: ReplyEnvelope,
        metadata: &DescriptorSet,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::parse_inner(envelope, metadata, None, None, work)
    }
    /// The client has already rejected input LOC and records newly discovered output LOC as unsupported spans.
    #[cfg(feature = "client")]
    pub(crate) fn parse_outputs(
        envelope: ReplyEnvelope,
        metadata: &DescriptorSet,
        directions: &[u8],
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        if directions.len() != metadata.len() {
            return Err(Kind::InvalidInput.into());
        }
        Self::parse_inner(envelope, metadata, Some(directions), None, work)
    }
    /// Admit the complete physical row total before allocating or charging any decoded row owner.
    #[cfg(any(test, feature = "client"))]
    pub(crate) fn parse_bounded(
        envelope: ReplyEnvelope,
        metadata: &DescriptorSet,
        maximum_rows: usize,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::parse_inner(envelope, metadata, None, Some(maximum_rows), work)
    }
    fn parse_inner(
        envelope: ReplyEnvelope,
        metadata: &DescriptorSet,
        directions: Option<&[u8]>,
        maximum_rows: Option<usize>,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        envelope.check_current_limits(work)?;
        metadata.check_scalar_row(work)?;
        charge(work, metadata.len())?;
        if directions.is_none()
            && metadata.role() == DescriptorRole::Markers
            && (0..metadata.len()).any(|i| {
                let field = metadata.field(i).expect("sealed descriptor ordinal");
                matches!(field.native().sql_type() & 0xfffe, 960 | 964 | 968)
                    && (field.width() != 4
                        || metadata.marker_direction(i)
                            != Some(super::format::MarkerDirection::Input))
            })
        {
            return Err(Kind::UnsupportedType.into());
        }
        let mut blocks_count = 0usize;
        let mut rows_count = 0usize;
        charge(work, envelope.parameter_count())?;
        for cp in envelope.parameters() {
            if cp.code_point() == 0x3901 {
                return Err(Kind::UnsupportedType.into());
            }
            let Some(shape) = dispatch(cp.code_point()) else {
                continue;
            };
            blocks_count = add(blocks_count, 1)?;
            charge(work, cp.expose().len())?;
            if !cp.expose().is_empty() {
                let header = header(
                    cp.expose(),
                    shape,
                    metadata.len(),
                    metadata.physical_width(),
                    role_resource(metadata.role()),
                    work,
                )?;
                rows_count = add(rows_count, header.count)?;
                if maximum_rows.is_some_and(|maximum| rows_count > maximum) {
                    return Err(Kind::Limit.into());
                }
            }
        }
        work.limits()
            .check(Resource::MetadataFields, add(metadata.len(), blocks_count)?)?;
        work.rows(u64::try_from(rows_count).map_err(|_| Kind::Overflow)?)?;
        let ledger = envelope.raw().ledger();
        let lease = owner_lease::<Self>(ledger, work)?;
        let mut layout =
            PaidVec::new(metadata.len(), role_resource(metadata.role()), ledger, work)?;
        let mut blocks = PaidVec::new(blocks_count, Resource::LogicalCodepoints, ledger, work)?;
        let mut rows = PaidVec::new(rows_count, Resource::ExecutionRows, ledger, work)?;
        work.limits().check(
            Resource::MetadataFields,
            add(layout.items.capacity(), blocks.items.capacity())?,
        )?;
        charge(work, metadata.len())?;
        for index in 0..metadata.len() {
            let field = metadata.field(index).ok_or(Kind::Internal)?;
            layout.items.push(LayoutField {
                native: field.native(),
                offset: field.data_offset(),
                class: if directions.is_some_and(|mask| {
                    mask[index] & OUTPUT_UNSUPPORTED != 0 || mask[index] & 3 == 0
                }) {
                    FieldClass::Scalar(super::cell::CellDescriptor::Unsupported(field.native()))
                } else {
                    field.class()
                },
                locator: field.locator_metadata(),
            });
        }
        charge(work, envelope.parameter_count())?;
        for (index, cp) in envelope.parameters().enumerate() {
            let Some(shape) = dispatch(cp.code_point()) else {
                continue;
            };
            charge(work, cp.expose().len())?;
            let raw = envelope
                .retain_parameter(index, work)?
                .ok_or(Kind::Internal)?;
            let block_lease = owner_lease::<DataBlock>(ledger, work)?;
            let first = rows.items.len();
            let block_index = blocks.items.len();
            let parsed = if raw.is_empty() {
                None
            } else {
                Some(header(
                    raw.expose(),
                    shape,
                    metadata.len(),
                    metadata.physical_width(),
                    role_resource(metadata.role()),
                    work,
                )?)
            };
            if let Some(header) = parsed {
                charge(work, header.count)?;
                for row_index in 0..header.count {
                    let row_start = add(header.data_start, mul(row_index, header.stride)?)?;
                    let indicator_bytes = mul(header.columns, header.indicator_step)?;
                    let indicator_start =
                        add(header.header_length, mul(row_index, indicator_bytes)?)?;
                    let row_raw = raw.record_slice(row_start, header.stride, work)?;
                    let row_lease = owner_lease::<DecodedRow>(ledger, work)?;
                    let mut cells = PaidVec::new(
                        layout.items.len(),
                        role_resource(metadata.role()),
                        ledger,
                        work,
                    )?;
                    charge(work, add(indicator_bytes, layout.items.len())?)?;
                    for (column, field) in layout.items.iter().enumerate() {
                        let indicator = if header.indicator_step == 0 {
                            0
                        } else {
                            i16_at(
                                raw.expose(),
                                add(indicator_start, mul(column, header.indicator_step)?)?,
                            )?
                        };
                        let cell = match field.class {
                            FieldClass::Scalar(descriptor) => {
                                DecodedCell::Scalar(SqlCell::decode_with_column_resource(
                                    column,
                                    descriptor,
                                    indicator,
                                    &row_raw,
                                    field.offset,
                                    role_resource(metadata.role()),
                                    work,
                                )?)
                            }
                            FieldClass::Locator(_) => {
                                let cell_raw =
                                    row_raw.slice(field.offset, field.native.width(), work)?;
                                let cell_lease = owner_lease::<WireLocator>(ledger, work)?;
                                charge(work, cell_raw.len())?;
                                let handle = if matches!(indicator, -1 | -2) {
                                    None
                                } else {
                                    Some(Zeroizing::new(i32_at(cell_raw.expose(), 0)?))
                                };
                                DecodedCell::Locator(WireLocator {
                                    raw: cell_raw,
                                    column,
                                    indicator,
                                    handle,
                                    _lease: cell_lease,
                                })
                            }
                            FieldClass::Array => return Err(Kind::UnsupportedType.into()),
                        };
                        cells.items.push(cell);
                    }
                    rows.items.push(DecodedRow {
                        raw: row_raw,
                        block: block_index,
                        indicators: indicator_start..add(indicator_start, indicator_bytes)?,
                        cells,
                        _lease: row_lease,
                    });
                }
            }
            let last = rows.items.len();
            blocks.items.push(DataBlock {
                raw,
                shape,
                header: parsed,
                rows: first..last,
                _lease: block_lease,
            });
        }
        Ok(Self {
            envelope,
            layout,
            blocks,
            rows,
            role: metadata.role(),
            _lease: lease,
        })
    }
    /// The original physical and expanded logical bytes keep all diagnostic/unknown CPs in order.
    pub fn envelope(&self) -> &ReplyEnvelope {
        &self.envelope
    }
    /// Count DATA CPs, including an explicitly empty CP and a valid zero-row block.
    pub fn block_count(&self) -> usize {
        self.blocks.items.len()
    }
    /// Count rows across all DATA CPs in wire order.
    pub fn row_count(&self) -> usize {
        self.rows.items.len()
    }
    #[cfg(feature = "client")]
    pub(crate) fn column_count(&self) -> usize {
        self.layout.items.len()
    }
    #[cfg(feature = "client")]
    pub(crate) fn has_locator_columns(&self) -> bool {
        self.layout
            .items
            .iter()
            .any(|field| field.locator.is_some())
    }
    /// Preserve result-column versus CALL-marker count policy without guessing real CALL association.
    pub const fn role(&self) -> DescriptorRole {
        self.role
    }
    /// Inspect copied fixed metadata without retaining names or the source metadata owner.
    pub fn native(&self, column: usize) -> Option<NativeScalarMetadata> {
        self.layout.items.get(column).map(|field| field.native)
    }
    /// Borrow a DATA block by wire ordinal.
    pub fn block(&self, index: usize) -> Option<RowBlockRef<'_>> {
        self.blocks
            .items
            .get(index)
            .map(|block| RowBlockRef { batch: self, block })
    }
    /// Borrow an owned row by zero-based batch ordinal.
    pub fn row(&self, index: usize) -> Option<RowRef<'_>> {
        self.rows
            .items
            .get(index)
            .map(|row| RowRef { batch: self, row })
    }
    /// Exact known pairs are host-status hints only, not readiness or a promise of another row.
    /// The later client combines SQLCA diagnostics before deciding whether the conversation is Ready.
    pub fn terminal_hint(&self) -> TerminalHint {
        match (self.envelope.error_class(), self.envelope.return_code()) {
            (0, 0) => TerminalHint::More,
            (1, 100) | (2, 701) => TerminalHint::End,
            (2, 700) => TerminalHint::CursorClosed,
            _ => TerminalHint::Unclassified,
        }
    }
    /// Recheck every retained frame, actual index capacity and physical/typed field under new policy.
    pub fn check_current_limits(&self, work: &mut OperationWork<'_>) -> Result<()> {
        self.envelope.check_current_limits(work)?;
        work.limits()
            .check(role_resource(self.role), self.layout.items.capacity())?;
        work.limits()
            .check(Resource::LogicalCodepoints, self.blocks.items.capacity())?;
        work.limits().check(
            Resource::MetadataFields,
            add(self.layout.items.capacity(), self.blocks.items.capacity())?,
        )?;
        work.limits()
            .check(Resource::ExecutionRows, self.rows.items.capacity())?;
        charge(
            work,
            add(
                add(self.layout.items.len(), self.blocks.items.len())?,
                self.rows.items.len(),
            )?,
        )?;
        for field in &self.layout.items {
            work.limits()
                .check(Resource::ValueBytes, field.native.width())?;
        }
        for block in &self.blocks.items {
            if let Some(header) = block.header {
                work.limits().check(Resource::RowBytes, header.stride)?;
                work.limits()
                    .check(role_resource(self.role), header.columns)?;
            }
        }
        for row in &self.rows.items {
            work.limits().check(Resource::RowBytes, row.raw.len())?;
            work.limits()
                .check(role_resource(self.role), row.cells.items.capacity())?;
            charge(work, row.cells.items.len())?;
            for cell in &row.cells.items {
                if let DecodedCell::Scalar(cell) = cell
                    && let CellRef::Value { value, .. } = cell.expose()
                {
                    work.limits()
                        .check(Resource::ValueBytes, typed_extent(value)?)?;
                }
            }
        }
        Ok(())
    }
    /// Charge model of batch inline state and its three native indexes, excluding element owners.
    pub fn index_charge(&self) -> u64 {
        self._lease.charged_bytes()
            + self.layout.lease.charged_bytes()
            + self.blocks.lease.charged_bytes()
            + self.rows.lease.charged_bytes()
    }
    #[allow(dead_code)]
    pub(crate) fn decoded_cell(&self, row: usize, column: usize) -> Option<DecodedCellRef<'_>> {
        match self.rows.items.get(row)?.cells.items.get(column)? {
            DecodedCell::Scalar(cell) => Some(DecodedCellRef::Scalar(cell)),
            DecodedCell::Locator(locator) => Some(DecodedCellRef::Locator {
                locator,
                metadata: self.layout.items.get(column)?.locator.as_ref()?,
            }),
        }
    }
}
impl<'a> RowBlockRef<'a> {
    /// Inspect the selected DATA family without requiring descriptor-family equality.
    pub const fn shape(&self) -> RowShape {
        self.block.shape
    }
    /// An empty CP has no fabricated token/count/header values.
    pub fn has_data(&self) -> bool {
        self.block.header.is_some()
    }
    /// Inspect declared row count only when a full valid header was present.
    pub fn row_count(&self) -> Option<usize> {
        self.block.header.map(|header| header.count)
    }
    /// A zero-row header can declare a different count because it contains no cell spans.
    pub fn column_count(&self) -> Option<usize> {
        self.block.header.map(|header| header.columns)
    }
    /// Inspect the token as opaque bits; no unobserved metadata-token equality is imposed.
    pub fn token(&self) -> Option<i32> {
        self.block.header.map(|header| header.token)
    }
    /// Inspect the declared indicator-entry stride, whose first two bytes hold the signed indicator.
    pub fn indicator_stride(&self) -> Option<usize> {
        self.block.header.map(|header| header.indicator_step)
    }
    /// Inspect actual row stride, including host padding.
    pub fn row_stride(&self) -> Option<usize> {
        self.block.header.map(|header| header.stride)
    }
    /// Preserve all header/indicator/data/unknown-tail bytes in one explicit bounded borrow.
    pub fn raw(&self) -> &'a RawRegion {
        &self.block.raw
    }
    /// Extended reserved bytes stay opaque; Original has no corresponding reserved region.
    pub fn reserved_raw(&self) -> Option<&'a [u8]> {
        (self.block.shape == RowShape::Extended && self.has_data())
            .then(|| &self.block.raw.expose()[12..16])
    }
    /// Preserve bytes beyond the computed row/indicator extent without treating them as extra rows.
    pub fn tail_raw(&self) -> Option<&'a [u8]> {
        self.block
            .header
            .map(|header| &self.block.raw.expose()[header.end..])
    }
    /// Borrow a row relative to this block; batch/global row ordinals remain separate.
    pub fn row(&self, index: usize) -> Option<RowRef<'a>> {
        if index >= self.block.rows.len() {
            return None;
        }
        self.batch.row(self.block.rows.start.checked_add(index)?)
    }
}
impl<'a> RowRef<'a> {
    /// Borrow row data only; offsets into cells are relative to this row, not the outer frame.
    pub fn raw(&self) -> &'a RawRegion {
        &self.row.raw
    }
    /// Borrow this row's complete indicator entries, including unused per-entry padding bytes.
    pub fn indicators_raw(&self) -> &'a [u8] {
        &self.batch.blocks.items[self.row.block].raw.expose()[self.row.indicators.clone()]
    }
    /// Inspect fixed column/marker count for this row.
    pub fn len(&self) -> usize {
        self.row.cells.items.len()
    }
    /// Zero-column rows remain real admitted rows.
    pub fn is_empty(&self) -> bool {
        self.row.cells.items.is_empty()
    }
    /// Borrow one closed scalar or LOC classification by zero-based ordinal.
    pub fn cell(&self, column: usize) -> Option<RowCellRef<'a>> {
        match self.row.cells.items.get(column)? {
            DecodedCell::Scalar(cell) => Some(RowCellRef::Scalar(cell)),
            DecodedCell::Locator(locator) => {
                let field = self.batch.layout.items.get(column)?;
                let FieldClass::Locator(kind) = field.class else {
                    return None;
                };
                Some(RowCellRef::Locator {
                    column: locator.column,
                    kind,
                    native: &field.native,
                    indicator: locator.indicator,
                    state: locator_state(locator.indicator),
                    raw: locator.raw.expose(),
                })
            }
        }
    }
}
fn dispatch(code: u16) -> Option<RowShape> {
    match code {
        0x3806 => Some(RowShape::Original),
        0x380e => Some(RowShape::Extended),
        _ => None,
    }
}
/// All rows' indicators precede all rows' data. Entry stride one cannot contain a signed16 value.
fn header(
    bytes: &[u8],
    shape: RowShape,
    columns: usize,
    physical_width: usize,
    column_resource: Resource,
    work: &OperationWork<'_>,
) -> Result<RowHeader> {
    let header_length = if shape == RowShape::Original { 14 } else { 20 };
    span(bytes, 0, header_length)?;
    let count = positive(i32_at(bytes, 4)?)?;
    let declared_columns = positive(i16_at(bytes, 8)?)?;
    let indicator_step = positive(i16_at(bytes, 10)?)?;
    let stride = if shape == RowShape::Original {
        positive(i16_at(bytes, 12)?)?
    } else {
        positive(i32_at(bytes, 16)?)?
    };
    // No cell/indicator spans exist in a count-zero header (parent F54; child decisions D43).
    if count != 0 && (declared_columns != columns || indicator_step == 1 || stride < physical_width)
    {
        return Err(Kind::InvalidLength.into());
    }
    work.limits().check(column_resource, declared_columns)?;
    work.limits().check(Resource::RowBytes, stride)?;
    let indicator_bytes = mul(mul(count, declared_columns)?, indicator_step)?;
    let data_start = add(header_length, indicator_bytes)?;
    let end = add(data_start, mul(count, stride)?)?;
    span(bytes, 0, end)?;
    Ok(RowHeader {
        token: i32_at(bytes, 0)?,
        count,
        columns: declared_columns,
        indicator_step,
        stride,
        header_length,
        data_start,
        end,
    })
}
fn locator_state(indicator: i16) -> LocatorState {
    match indicator {
        -1 => LocatorState::Null,
        -2 => LocatorState::MappingError,
        _ => LocatorState::Value,
    }
}
fn role_resource(role: DescriptorRole) -> Resource {
    match role {
        DescriptorRole::Columns => Resource::Columns,
        DescriptorRole::Markers => Resource::Markers,
    }
}
/// Typed UTF8/decimal capacities can exceed their physical wire width after successful decoding.
fn typed_extent(value: &SqlValue) -> Result<usize> {
    let capacity = value
        .retained_bytes()
        .checked_sub(size_of::<SqlValue>())
        .ok_or(Kind::Internal)?;
    let logical = match value.expose() {
        ValueRef::Null => 0,
        ValueRef::I16 { .. } => 2,
        ValueRef::I32 { .. } | ValueRef::F32Bits(_) => 4,
        ValueRef::I64 { .. } | ValueRef::F64Bits(_) => 8,
        ValueRef::Decimal(value) => value.expose_digits().len(),
        ValueRef::Text(value) | ValueRef::Clob(value) | ValueRef::Dbclob(value) => value.len(),
        ValueRef::Binary(value) | ValueRef::Blob(value) => value.len(),
        ValueRef::Boolean(_) => 1,
        ValueRef::Date(_) => 10,
        ValueRef::Time(_) => 8,
        ValueRef::Timestamp(value) => {
            if value.precision() == 0 {
                19
            } else {
                add(20, usize::from(value.precision()))?
            }
        }
    };
    Ok(capacity.max(logical))
}
struct PaidVec<T> {
    items: Vec<T>,
    lease: RetentionLease,
}
impl<T> PaidVec<T> {
    /// Native headers and requested/actual capacities are admitted before any row/cell is exposed.
    fn new(
        count: usize,
        resource: Resource,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        work.limits().check(resource, count)?;
        let requested = mul(count, size_of::<T>())?;
        let bytes = add(requested, size_of::<Self>())?;
        let mut lease = ledger.lease(bytes, 1)?;
        charge(work, bytes)?;
        let mut items = Vec::new();
        items
            .try_reserve_exact(count)
            .map_err(|_| Kind::Allocation)?;
        work.limits().check(resource, items.capacity())?;
        let extra = mul(
            items.capacity().checked_sub(count).ok_or(Kind::Internal)?,
            size_of::<T>(),
        )?;
        lease.grow(extra)?;
        charge(work, extra)?;
        Ok(Self { items, lease })
    }
}
fn owner_lease<T>(ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<RetentionLease> {
    charge(work, size_of::<T>())?;
    ledger.lease(size_of::<T>(), 1)
}
fn charge(work: &mut OperationWork<'_>, count: usize) -> Result<()> {
    work.charge(u64::try_from(count).map_err(|_| Kind::Overflow)?)
}
fn positive(value: impl Into<i64>) -> Result<usize> {
    usize::try_from(value.into()).map_err(|_| Kind::InvalidLength.into())
}
fn add(a: usize, b: usize) -> Result<usize> {
    a.checked_add(b).ok_or_else(|| Kind::Overflow.into())
}
fn mul(a: usize, b: usize) -> Result<usize> {
    a.checked_mul(b).ok_or_else(|| Kind::Overflow.into())
}
fn span(bytes: &[u8], offset: usize, length: usize) -> Result<&[u8]> {
    bytes
        .get(offset..add(offset, length)?)
        .ok_or_else(|| Kind::InvalidLength.into())
}
fn i16_at(bytes: &[u8], offset: usize) -> Result<i16> {
    Ok(i16::from_be_bytes(
        span(bytes, offset, 2)?
            .try_into()
            .map_err(|_| Kind::Internal)?,
    ))
}
fn i32_at(bytes: &[u8], offset: usize) -> Result<i32> {
    Ok(i32::from_be_bytes(
        span(bytes, offset, 4)?
            .try_into()
            .map_err(|_| Kind::Internal)?,
    ))
}
macro_rules! redacted { ($($name:ty),*) => { $(
    impl fmt::Debug for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL row { redacted }") } }
    impl fmt::Display for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL row { redacted }") } }
)* }; }
redacted!(
    RowBatch,
    RowBlockRef<'_>,
    RowRef<'_>,
    RowCellRef<'_>,
    WireLocator,
    DecodedCellRef<'_>
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::cell::CellDescriptor;
    use crate::database::format::{
        MetadataContext, MetadataRecordRef, MetadataReply, TemporalPolicy,
    };
    use crate::database::limits::{DatabaseLimits, ENTRY_BYTES, WorkBudget};
    #[test]
    fn native_row_index_header_and_actual_capacity_are_paid_until_drop() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let before = ledger.used().unwrap();
        let index = PaidVec::<u64>::new(3, Resource::ExecutionRows, &ledger, &mut work).unwrap();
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
    fn envelope(
        code: u16,
        payload: &[u8],
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> ReplyEnvelope {
        let mut bytes = vec![0; 46 + payload.len()];
        let length = u32::try_from(bytes.len()).unwrap();
        bytes[..4].copy_from_slice(&length.to_be_bytes());
        bytes[6..8].copy_from_slice(&[0xe0, 4]);
        bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
        bytes[40..44].copy_from_slice(&u32::try_from(payload.len() + 6).unwrap().to_be_bytes());
        bytes[44..46].copy_from_slice(&code.to_be_bytes());
        bytes[46..].copy_from_slice(payload);
        let raw = RawRegion::copy(
            super::super::cell::RawBackingKind::Frame,
            &bytes,
            ledger,
            work,
        )
        .unwrap();
        ReplyEnvelope::parse(&raw, work).unwrap()
    }
    #[test]
    fn private_locator_preserves_signed_handle_bits_and_never_synthesizes_null_or_mapping_handles()
    {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let mut format = [0; 80];
        format[4..8].copy_from_slice(&1i32.to_be_bytes());
        format[12..16].copy_from_slice(&4i32.to_be_bytes());
        format[18..20].copy_from_slice(&964i16.to_be_bytes());
        format[20..24].copy_from_slice(&4i32.to_be_bytes());
        format[28..30].copy_from_slice(&37i16.to_be_bytes());
        format[33..37].copy_from_slice(&(-17i32).to_be_bytes());
        format[42..46].copy_from_slice(&i32::MAX.to_be_bytes());
        let metadata = MetadataReply::parse(
            envelope(0x380c, &format, &ledger, &mut work),
            MetadataContext {
                server_ccsid: 37,
                temporal: TemporalPolicy::Iso,
            },
            &mut work,
        )
        .unwrap();
        let MetadataRecordRef::Descriptors(set) = metadata.record(0).unwrap() else {
            panic!()
        };
        for indicator in [0, -1, -2, -7] {
            let mut data = [0; 26];
            data[4..8].copy_from_slice(&1i32.to_be_bytes());
            data[8..10].copy_from_slice(&1i16.to_be_bytes());
            data[10..12].copy_from_slice(&2i16.to_be_bytes());
            data[16..20].copy_from_slice(&4i32.to_be_bytes());
            data[20..22].copy_from_slice(&i16::try_from(indicator).unwrap().to_be_bytes());
            data[22..26].copy_from_slice(&[0x80, 0xff, 0, 1]);
            let batch =
                RowBatch::parse(envelope(0x380e, &data, &ledger, &mut work), set, &mut work)
                    .unwrap();
            let DecodedCellRef::Locator { locator, metadata } = batch.decoded_cell(0, 0).unwrap()
            else {
                panic!()
            };
            let expected = i32::from_be_bytes([0x80, 0xff, 0, 1]);
            assert_eq!(
                locator.handle(),
                if matches!(indicator, -1 | -2) {
                    None
                } else {
                    Some(&expected)
                }
            );
            assert_eq!(locator.indicator(), indicator as i16);
            assert_eq!(locator.column(), 0);
            assert_eq!(metadata.kind, LocatorKind::Clob);
            assert_eq!(metadata.ccsid, 37);
            assert_eq!(metadata.hint, Some(-17));
            assert_eq!(metadata.maximum, Some(i32::MAX));
        }
    }
    #[test]
    fn requested_total_is_rejected_before_row_admission_or_decoded_allocation() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let mut format = [0; 80];
        format[4..8].copy_from_slice(&1i32.to_be_bytes());
        format[12..16].copy_from_slice(&4i32.to_be_bytes());
        format[18..20].copy_from_slice(&497u16.to_be_bytes());
        format[20..24].copy_from_slice(&4i32.to_be_bytes());
        let metadata = MetadataReply::parse(
            envelope(0x380c, &format, &ledger, &mut work),
            MetadataContext {
                server_ccsid: 37,
                temporal: TemporalPolicy::Iso,
            },
            &mut work,
        )
        .unwrap();
        let MetadataRecordRef::Descriptors(set) = metadata.record(0).unwrap() else {
            panic!()
        };
        let mut data = [0; 32];
        data[4..8].copy_from_slice(&2i32.to_be_bytes());
        data[8..10].copy_from_slice(&1i16.to_be_bytes());
        data[10..12].copy_from_slice(&2i16.to_be_bytes());
        data[16..20].copy_from_slice(&4i32.to_be_bytes());
        let retained = ledger.used().unwrap();
        assert_eq!(
            RowBatch::parse_bounded(
                envelope(0x380e, &data, &ledger, &mut work),
                set,
                1,
                &mut work
            )
            .unwrap_err()
            .kind(),
            Kind::Limit
        );
        assert_eq!(ledger.used().unwrap(), retained);
        // The full remaining allowance is still admissible; rejected physical rows were never counted.
        let cap = work.limits().get(Resource::ExecutionRows);
        work.rows(cap).unwrap();
    }
    #[test]
    fn private_scalar_count_resource_cannot_be_replaced_with_a_byte_cap() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let raw = RawRegion::copy(
            super::super::cell::RawBackingKind::Row,
            &[0; 4],
            &ledger,
            &mut work,
        )
        .unwrap();
        let before = ledger.used().unwrap();
        let descriptor = CellDescriptor::Unsupported(NativeScalarMetadata::new(60000, 0, 4, 0, 0));
        assert_eq!(
            SqlCell::decode_with_column_resource(
                0,
                descriptor,
                0,
                &raw,
                0,
                Resource::ValueBytes,
                &mut work
            )
            .unwrap_err()
            .kind(),
            Kind::InvalidInput
        );
        assert_eq!(ledger.used().unwrap(), before);
    }
}
