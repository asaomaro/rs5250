//! Fresh parameter descriptors and rows share a sealed scalar emission kernel.
//! Reference facts: AS400JDBCPreparedStatementImpl.changeDescriptor/commonExecuteBefore,
//! DBOriginalData/DBExtendedData, DBSQLDescriptorDS and DBSQLRequestDS.
//! Facts: 20261117-native-hostserver-database/research.md F56/F57; native ownership/atomicity:
//! that work's 02-wire-formats/decisions.md D49–D51. Received Super bytes and names are never echoed.
//! A plan owns only paid fixed fields and bounded reservation scratch, borrowing immutable values.
use super::{
    cell::{CellDescriptor, NativeScalarMetadata, RawBackingKind, RawRegion},
    error::{DatabaseErrorKind as Kind, Result},
    format::{
        ColumnDescriptor, DescriptorRole, DescriptorSet, FieldClass, LocatorKind, MarkerDirection,
    },
    limits::{OperationWork, Resource, RetainedLedger, RetentionLease},
    request::{FormatOverlay, MarkerRow},
    value::{ScalarPlan, SqlValue, ValueDescriptor, ValueRef},
};
use std::{fmt, mem::size_of};
mod dimensions;
use dimensions::{Canonical, Reservation};

/// Only Original and Extended are outgoing parameter representations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterShape {
    Original,
    Extended,
}
impl ParameterShape {
    fn extended(self) -> bool {
        self == Self::Extended
    }
    fn format_header(self) -> usize {
        if self.extended() { 16 } else { 8 }
    }
    fn field_stride(self) -> usize {
        if self.extended() { 64 } else { 54 }
    }
    fn row_header(self) -> usize {
        if self.extended() { 20 } else { 14 }
    }
}
/// Values are borrowed; copying a binding never copies or detaches its secret owner.
/// A native SqlValue::null is normalized to the same state as Null.
#[derive(Clone, Copy)]
pub enum Binding<'a> {
    Value(&'a SqlValue),
    Null,
    Default,
    Unassigned,
    Output,
}

/// A wire atom is not a remote capability. The later registry validates identity/lifetime first.
#[derive(Clone, Copy)]
pub(crate) struct InputLocatorWire<'a> {
    column: usize,
    kind: LocatorKind,
    ccsid: u16,
    handle: &'a i32,
}
#[cfg_attr(not(feature = "client"), allow(dead_code))]
impl<'a> InputLocatorWire<'a> {
    /// Borrow all handle bits only after the statement/marker registry has validated their ownership.
    pub(crate) const fn new(column: usize, kind: LocatorKind, ccsid: u16, handle: &'a i32) -> Self {
        Self {
            column,
            kind,
            ccsid,
            handle,
        }
    }
}
#[derive(Clone, Copy)]
#[cfg_attr(not(feature = "client"), allow(dead_code))]
pub(crate) enum BindingInput<'a> {
    Public(Binding<'a>),
    Locator(InputLocatorWire<'a>),
}

enum FieldEmit<'a> {
    Scalar(ScalarPlan<'a>),
    Zero,
    Reservation(Reservation),
    Locator(&'a i32),
}
struct BoundField<'a> {
    source: NativeScalarMetadata,
    outbound: NativeScalarMetadata,
    direction: MarkerDirection,
    offset: usize,
    indicator: i16,
    emit: FieldEmit<'a>,
}
/// Sealed immutable input plan; it can outlive the received metadata but never its borrowed values.
/// ```compile_fail
/// use ts5250_hostserver::database::binding::BindingPlan;
/// fn copy(plan: &BindingPlan<'_>) -> BindingPlan<'_> { plan.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::binding::BindingPlan;
/// fn serialize(plan: &BindingPlan<'_>) { let _ = serde_json::to_string(plan); }
/// ```
pub struct BindingPlan<'a> {
    fields: PaidFields<'a>,
    shape: ParameterShape,
    stride: usize,
    max_value: usize,
    descriptor_length: usize,
    row_length: usize,
    output_expected: bool,
    ledger: RetainedLedger,
    _lease: RetentionLease,
}
impl<'a> BindingPlan<'a> {
    /// Validate all states/directions and immutable scalars before any caller output is available.
    pub fn new(
        metadata: &DescriptorSet,
        shape: ParameterShape,
        bindings: &[Binding<'a>],
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::with_resolver(
            metadata,
            shape,
            bindings.len(),
            |index, _| Ok(BindingInput::Public(bindings[index])),
            ledger,
            work,
        )
    }
    /// Private input LOCs are supplied by the later statement registry, never public integer values.
    #[cfg(test)]
    pub(crate) fn with_input_locators(
        metadata: &DescriptorSet,
        shape: ParameterShape,
        bindings: &[BindingInput<'a>],
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Self::with_resolver(
            metadata,
            shape,
            bindings.len(),
            |index, _| Ok(bindings[index]),
            ledger,
            work,
        )
    }
    /// Resolve each private locator only after charging that field's work.
    pub(crate) fn with_resolver(
        metadata: &DescriptorSet,
        shape: ParameterShape,
        count: usize,
        input: impl Fn(usize, &mut OperationWork<'_>) -> Result<BindingInput<'a>>,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        if metadata.role() != DescriptorRole::Markers {
            return Err(Kind::InvalidInput.into());
        }
        metadata.check_scalar_row(work)?;
        work.limits().check(Resource::Markers, count)?;
        if count != metadata.len() {
            return Err(Kind::InvalidInput.into());
        }
        let stride = metadata.physical_width();
        let descriptor_length = add(shape.format_header(), mul(count, shape.field_stride())?)?;
        let row_length = add(add(shape.row_header(), mul(count, 2)?)?, stride)?;
        check_shape(shape, count, stride)?;
        work.limits().check(Resource::RowBytes, stride)?;
        work.limits()
            .check(Resource::FrameBytes, descriptor_length)?;
        work.limits().check(Resource::FrameBytes, row_length)?;
        let lease = owner_lease::<Self>(ledger, work)?;
        let mut fields = PaidFields::new(count, ledger, work)?;
        let mut max_value = 0;
        let mut output_expected = false;
        charge(work, count)?;
        for index in 0..count {
            let field = metadata.field(index).ok_or(Kind::Internal)?;
            let direction = metadata.marker_direction(index).ok_or(Kind::Internal)?;
            let canonical = Canonical::new(field, work)?;
            if matches!(direction, MarkerDirection::Unsupported(_)) {
                return Err(Kind::UnsupportedType.into());
            }
            if is_locator(field.native().sql_type())
                && (field.width() != 4 || direction != MarkerDirection::Input)
            {
                return Err(Kind::UnsupportedType.into());
            }
            output_expected |= matches!(
                direction,
                MarkerDirection::Output | MarkerDirection::InputOutput
            );
            let incoming = match input(index, work)? {
                BindingInput::Public(Binding::Value(value))
                    if matches!(value.expose(), ValueRef::Null) =>
                {
                    BindingInput::Public(Binding::Null)
                }
                value => value,
            };
            let (indicator, emit) =
                prepare_field(index, field, &canonical, direction, incoming, work)?;
            max_value = max_value.max(field.width());
            fields.items.push(BoundField {
                source: field.native(),
                outbound: canonical.outbound,
                direction,
                offset: field.data_offset(),
                indicator,
                emit,
            });
        }
        Ok(Self {
            fields,
            shape,
            stride,
            max_value,
            descriptor_length,
            row_length,
            output_expected,
            ledger: ledger.clone(),
            _lease: lease,
        })
    }
    /// Inspect the outgoing family without inferring it from a received Super descriptor.
    pub const fn shape(&self) -> ParameterShape {
        self.shape
    }
    /// Inspect the exact number of marker slots, including output-only reservations.
    pub fn len(&self) -> usize {
        self.fields.items.len()
    }
    /// Zero markers are represented explicitly rather than by a missing metadata header.
    pub fn is_empty(&self) -> bool {
        self.fields.items.is_empty()
    }
    /// Inspect physical data stride; header and indicator bytes belong to the frame cap instead.
    pub const fn physical_stride(&self) -> usize {
        self.stride
    }
    /// Preserve original direction separately from the fresh descriptor's zero parameter-type byte.
    pub fn direction(&self, index: usize) -> Option<MarkerDirection> {
        self.fields.items.get(index).map(|field| field.direction)
    }
    /// Preserve the received native type/CCSID/dimensions without confusing them with canonical output.
    pub fn source_native(&self, index: usize) -> Option<NativeScalarMetadata> {
        self.fields.items.get(index).map(|field| field.source)
    }
    /// Inspect exactly the fields that the fresh descriptor will emit.
    pub fn outbound_native(&self, index: usize) -> Option<NativeScalarMetadata> {
        self.fields.items.get(index).map(|field| field.outbound)
    }
    /// Inspect the input state indicator without interpreting output-row indicator semantics.
    pub fn indicator(&self, index: usize) -> Option<i16> {
        self.fields.items.get(index).map(|field| field.indicator)
    }
    /// Output expectation includes input/output markers even when their input state is NULL/default.
    pub const fn output_expected(&self) -> bool {
        self.output_expected
    }
    /// Recheck only retained plans/inputs; the original metadata owner is no longer retained.
    pub fn check_current_limits(&self, work: &mut OperationWork<'_>) -> Result<()> {
        work.limits()
            .check(Resource::Markers, self.fields.items.capacity())?;
        work.limits()
            .check(Resource::MetadataFields, self.fields.items.capacity())?;
        work.limits().check(Resource::RowBytes, self.stride)?;
        work.limits()
            .check(Resource::FrameBytes, self.descriptor_length)?;
        work.limits().check(Resource::FrameBytes, self.row_length)?;
        charge(work, self.fields.items.len())?;
        for field in &self.fields.items {
            work.limits()
                .check(Resource::ValueBytes, field.outbound.width())?;
            if let FieldEmit::Scalar(plan) = &field.emit {
                plan.check_current_limits(work)?;
            }
        }
        Ok(())
    }
    /// Count both payload lengths after checking the current policy, without encoding scratch.
    pub fn encoded_lengths(&self, work: &mut OperationWork<'_>) -> Result<(usize, usize)> {
        self.check_current_limits(work)?;
        Ok((self.descriptor_length, self.row_length))
    }
    /// Admit all descriptor work before its first byte changes; preserve unused caller tail.
    pub fn encode_descriptor_into(
        &self,
        out: &mut [u8],
        work: &mut OperationWork<'_>,
    ) -> Result<usize> {
        self.check_current_limits(work)?;
        if out.len() < self.descriptor_length {
            return Err(Kind::OutputTooSmall.into());
        }
        work.charge(self.descriptor_work()?)?;
        self.emit_descriptor(&mut out[..self.descriptor_length]);
        Ok(self.descriptor_length)
    }
    /// Admit all field work before its first byte changes; later fields cannot fail half a row.
    pub fn encode_row_into(&self, out: &mut [u8], work: &mut OperationWork<'_>) -> Result<usize> {
        self.check_current_limits(work)?;
        if out.len() < self.row_length {
            return Err(Kind::OutputTooSmall.into());
        }
        work.charge(self.row_work()?)?;
        self.emit_row(&mut out[..self.row_length]);
        Ok(self.row_length)
    }
    /// Treat descriptor and row as one atomic caller-buffer operation, including short second output.
    pub fn encode_pair_into(
        &self,
        descriptor: &mut [u8],
        row: &mut [u8],
        work: &mut OperationWork<'_>,
    ) -> Result<(usize, usize)> {
        self.check_current_limits(work)?;
        if descriptor.len() < self.descriptor_length || row.len() < self.row_length {
            return Err(Kind::OutputTooSmall.into());
        }
        work.charge(self.pair_work()?)?;
        self.emit_descriptor(&mut descriptor[..self.descriptor_length]);
        self.emit_row(&mut row[..self.row_length]);
        Ok((self.descriptor_length, self.row_length))
    }
    /// Allocate independent paid zeroizing payloads; no hidden full-row staging or owner extraction.
    pub fn encode_owned(&self, work: &mut OperationWork<'_>) -> Result<EncodedBindings> {
        self.check_current_limits(work)?;
        work.charge(self.pair_work()?)?;
        let lease = owner_lease::<EncodedBindings>(&self.ledger, work)?;
        let descriptor = RawRegion::allocate_with(
            RawBackingKind::Frame,
            self.descriptor_length,
            &self.ledger,
            work,
            |out, _| {
                self.emit_descriptor(out);
                Ok(())
            },
        )?;
        let row = RawRegion::allocate_with(
            RawBackingKind::Frame,
            self.row_length,
            &self.ledger,
            work,
            |out, _| {
                self.emit_row(out);
                Ok(())
            },
        )?;
        Ok(EncodedBindings {
            descriptor,
            row,
            shape: self.shape,
            stride: self.stride,
            max_value: self.max_value,
            markers: self.len(),
            output_expected: self.output_expected,
            _lease: lease,
        })
    }
    fn descriptor_work(&self) -> Result<u64> {
        let (header, field) = if self.shape.extended() {
            (12, 14)
        } else {
            (8, 12)
        };
        units(add(
            add(self.descriptor_length, header)?,
            mul(self.len(), field)?,
        )?)
    }
    fn row_work(&self) -> Result<u64> {
        let header_writes = if self.shape.extended() { 16 } else { 14 };
        let mut amount = units(add(
            self.row_length,
            add(header_writes, mul(self.len(), 2)?)?,
        )?)?;
        for field in &self.fields.items {
            let extra = match &field.emit {
                FieldEmit::Scalar(plan) => plan.emit_work(),
                FieldEmit::Zero => 0,
                FieldEmit::Reservation(reservation) => {
                    units(reservation.emit_work(field.outbound.width()))?
                }
                FieldEmit::Locator(_) => 4,
            };
            amount = amount.checked_add(extra).ok_or(Kind::Overflow)?;
        }
        Ok(amount)
    }
    fn pair_work(&self) -> Result<u64> {
        self.descriptor_work()?
            .checked_add(self.row_work()?)
            .ok_or_else(|| Kind::Overflow.into())
    }
    fn emit_descriptor(&self, out: &mut [u8]) {
        out.fill(0);
        put_i32(out, 0, 1);
        if self.shape.extended() {
            put_i32(out, 4, self.len() as i32);
            put_i32(out, 12, self.stride as i32);
        } else {
            put_i16(out, 4, self.len() as i16);
            put_i16(out, 6, self.stride as i16);
        }
        for (index, field) in self.fields.items.iter().enumerate() {
            let at = self.shape.format_header() + index * self.shape.field_stride();
            put_i16(out, at, self.shape.field_stride() as i16);
            put_u16(out, at + 2, field.outbound.sql_type());
            if self.shape.extended() {
                put_i32(out, at + 4, field.outbound.width() as i32);
            } else {
                put_i16(out, at + 4, field.outbound.width() as i16);
            }
            let scale = at + if self.shape.extended() { 8 } else { 6 };
            put_i16(out, scale, field.outbound.scale());
            put_i16(out, scale + 2, field.outbound.precision());
            put_u16(out, scale + 4, field.outbound.ccsid());
        }
    }
    fn emit_row(&self, out: &mut [u8]) {
        out.fill(0);
        put_i32(out, 0, 1);
        put_i32(out, 4, 1);
        put_i16(out, 8, self.len() as i16);
        put_i16(out, 10, 2);
        if self.shape.extended() {
            put_i32(out, 16, self.stride as i32);
        } else {
            put_i16(out, 12, self.stride as i16);
        }
        let start = self.shape.row_header() + self.len() * 2;
        for (index, field) in self.fields.items.iter().enumerate() {
            put_i16(out, self.shape.row_header() + index * 2, field.indicator);
            let slot =
                &mut out[start + field.offset..start + field.offset + field.outbound.width()];
            match &field.emit {
                FieldEmit::Scalar(plan) => plan.emit(slot),
                FieldEmit::Zero => {}
                FieldEmit::Reservation(reservation) => reservation.emit(slot),
                FieldEmit::Locator(handle) => slot.copy_from_slice(&handle.to_be_bytes()),
            }
        }
    }
}

/// Paid encoded payloads remain separate from the final paid request owner while both are retained.
/// ```compile_fail
/// use ts5250_hostserver::database::binding::EncodedBindings;
/// fn copy(value: &EncodedBindings) -> EncodedBindings { value.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::binding::EncodedBindings;
/// fn serialize(value: &EncodedBindings) { let _ = serde_json::to_string(value); }
/// ```
pub struct EncodedBindings {
    descriptor: RawRegion,
    row: RawRegion,
    shape: ParameterShape,
    stride: usize,
    max_value: usize,
    markers: usize,
    output_expected: bool,
    _lease: RetentionLease,
}
impl EncodedBindings {
    /// Explicitly borrow encoded descriptor bytes, never a received Super overlay.
    pub fn descriptor_raw(&self) -> &RawRegion {
        &self.descriptor
    }
    /// Explicitly borrow one encoded row; its physical backing is frame-sized, not row-stride-sized.
    pub fn row_raw(&self) -> &RawRegion {
        &self.row
    }
    /// Recheck both actual backing capacities and typed dimensions before borrowing request overlays.
    pub fn check_current_limits(&self, work: &OperationWork<'_>) -> Result<()> {
        work.limits()
            .check(Resource::FrameBytes, self.descriptor.backing_capacity())?;
        work.limits()
            .check(Resource::FrameBytes, self.row.backing_capacity())?;
        work.limits().check(Resource::Markers, self.markers)?;
        work.limits().check(Resource::RowBytes, self.stride)?;
        work.limits().check(Resource::ValueBytes, self.max_value)
    }
    #[allow(dead_code)]
    pub(crate) fn descriptor_overlay(
        &self,
        work: &mut OperationWork<'_>,
    ) -> Result<FormatOverlay<'_>> {
        self.check_current_limits(work)?;
        FormatOverlay::bounded(
            self.descriptor.expose(),
            self.shape.extended(),
            self.markers,
            self.stride,
            self.max_value,
            work,
        )?
        .with_backing_capacity(self.descriptor.backing_capacity(), work)
    }
    #[allow(dead_code)]
    pub(crate) fn marker_row(&self, work: &mut OperationWork<'_>) -> Result<MarkerRow<'_>> {
        self.check_current_limits(work)?;
        MarkerRow::bounded(
            self.row.expose(),
            self.shape.extended(),
            self.markers,
            self.stride,
            self.max_value,
            self.output_expected,
            work,
        )?
        .with_backing_capacity(self.row.backing_capacity(), work)
    }
}
fn prepare_field<'a>(
    index: usize,
    field: &ColumnDescriptor,
    canonical: &Canonical,
    direction: MarkerDirection,
    input: BindingInput<'a>,
    work: &mut OperationWork<'_>,
) -> Result<(i16, FieldEmit<'a>)> {
    if direction == MarkerDirection::Output {
        if !matches!(input, BindingInput::Public(Binding::Output)) {
            return Err(Kind::InvalidInput.into());
        }
        return Ok((
            0,
            FieldEmit::Reservation(Reservation::new(
                canonical.scalar.ok_or(Kind::UnsupportedType)?,
                work,
            )?),
        ));
    }
    match input {
        BindingInput::Public(Binding::Output) => Err(Kind::InvalidInput.into()),
        BindingInput::Public(Binding::Null) => {
            if !field.nullable() {
                return Err(Kind::InvalidValue.into());
            }
            Ok((-1, FieldEmit::Zero))
        }
        BindingInput::Public(Binding::Default) => Ok((-5, FieldEmit::Zero)),
        BindingInput::Public(Binding::Unassigned) => Ok((-7, FieldEmit::Zero)),
        BindingInput::Public(Binding::Value(value)) => {
            let descriptor = canonical.scalar.ok_or(Kind::UnsupportedType)?;
            if matches!(value.expose(), ValueRef::I64 { scale, .. } if scale != 0) {
                return Err(Kind::UnsupportedType.into());
            }
            value.check_current_limits(work)?;
            Ok((
                0,
                FieldEmit::Scalar(descriptor.prepare_encode(value, work)?),
            ))
        }
        BindingInput::Locator(locator) => {
            let FieldClass::Locator(kind) = field.class() else {
                return Err(Kind::UnsupportedType.into());
            };
            if locator.column != index
                || locator.kind != kind
                || locator.ccsid != field.native().ccsid()
            {
                return Err(Kind::WrongOwner.into());
            }
            Ok((0, FieldEmit::Locator(locator.handle)))
        }
    }
}
struct PaidFields<'a> {
    items: Vec<BoundField<'a>>,
    _lease: RetentionLease,
}
impl<'a> PaidFields<'a> {
    fn new(count: usize, ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<Self> {
        work.limits().check(Resource::Markers, count)?;
        work.limits().check(Resource::MetadataFields, count)?;
        let requested = mul(count, size_of::<BoundField<'a>>())?;
        let bytes = add(requested, size_of::<Self>())?;
        let mut lease = ledger.lease(bytes, 1)?;
        charge(work, bytes)?;
        let mut items = Vec::new();
        items
            .try_reserve_exact(count)
            .map_err(|_| Kind::Allocation)?;
        work.limits().check(Resource::Markers, items.capacity())?;
        work.limits()
            .check(Resource::MetadataFields, items.capacity())?;
        let extra = mul(
            items.capacity().checked_sub(count).ok_or(Kind::Internal)?,
            size_of::<BoundField<'a>>(),
        )?;
        lease.grow(extra)?;
        charge(work, extra)?;
        Ok(Self {
            items,
            _lease: lease,
        })
    }
}
fn check_shape(shape: ParameterShape, count: usize, stride: usize) -> Result<()> {
    i16::try_from(count).map_err(|_| Kind::InvalidLength)?;
    if shape.extended() {
        i32::try_from(stride).map_err(|_| Kind::InvalidLength)?;
    } else {
        i16::try_from(stride).map_err(|_| Kind::InvalidLength)?;
    }
    Ok(())
}
fn is_locator(native: u16) -> bool {
    matches!(native & 0xfffe, 960 | 964 | 968)
}
fn owner_lease<T>(ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> Result<RetentionLease> {
    charge(work, size_of::<T>())?;
    ledger.lease(size_of::<T>(), 1)
}
fn units(value: usize) -> Result<u64> {
    u64::try_from(value).map_err(|_| Kind::Overflow.into())
}
fn charge(work: &mut OperationWork<'_>, value: usize) -> Result<()> {
    work.charge(units(value)?)
}
fn add(a: usize, b: usize) -> Result<usize> {
    a.checked_add(b).ok_or_else(|| Kind::Overflow.into())
}
fn mul(a: usize, b: usize) -> Result<usize> {
    a.checked_mul(b).ok_or_else(|| Kind::Overflow.into())
}
fn put_i16(out: &mut [u8], at: usize, value: i16) {
    out[at..at + 2].copy_from_slice(&value.to_be_bytes());
}
fn put_u16(out: &mut [u8], at: usize, value: u16) {
    out[at..at + 2].copy_from_slice(&value.to_be_bytes());
}
fn put_i32(out: &mut [u8], at: usize, value: i32) {
    out[at..at + 4].copy_from_slice(&value.to_be_bytes());
}
macro_rules! redacted { ($($name:ty),*) => { $(
    impl fmt::Debug for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL binding { redacted }") } }
    impl fmt::Display for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL binding { redacted }") } }
)* }; }
redacted!(
    Binding<'_>,
    BindingPlan<'_>,
    EncodedBindings,
    InputLocatorWire<'_>,
    BindingInput<'_>
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{
        format::{FormatShape, MetadataContext, MetadataRecordRef, MetadataReply, TemporalPolicy},
        limits::{DatabaseLimits, ENTRY_BYTES, WorkBudget},
        request::{StatementKind, StatementRequest, StatementTarget, WireHandle},
        wire::ReplyEnvelope,
    };
    fn metadata(
        ty: u16,
        direction: u8,
        ccsid: u16,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> MetadataReply {
        let mut bytes = [0; 126];
        put_i32(&mut bytes, 0, 126);
        bytes[6..8].copy_from_slice(&[0xe0, 4]);
        bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
        put_i32(&mut bytes, 40, 86);
        put_u16(&mut bytes, 44, 0x380d);
        put_i32(&mut bytes, 46 + 4, 1);
        put_i32(&mut bytes, 46 + 12, 4);
        put_u16(&mut bytes, 46 + 18, ty);
        put_i32(&mut bytes, 46 + 20, 4);
        put_u16(&mut bytes, 46 + 28, ccsid);
        bytes[46 + 30] = direction;
        let raw = RawRegion::copy(RawBackingKind::Frame, &bytes, ledger, work).unwrap();
        let envelope = ReplyEnvelope::parse(&raw, work).unwrap();
        MetadataReply::parse(
            envelope,
            MetadataContext {
                server_ccsid: 37,
                temporal: TemporalPolicy::Iso,
            },
            work,
        )
        .unwrap()
    }
    fn set(metadata: &MetadataReply) -> &DescriptorSet {
        let MetadataRecordRef::Descriptors(set) = metadata.record(0).unwrap() else {
            panic!()
        };
        set
    }
    #[test]
    fn native_plan_index_header_actual_capacity_and_owner_lifetime_are_independently_paid() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let before = ledger.used().unwrap();
        let fields = PaidFields::new(3, &ledger, &mut work).unwrap();
        let native =
            size_of::<PaidFields<'_>>() + fields.items.capacity() * size_of::<BoundField<'_>>();
        assert_eq!(fields._lease.charged_bytes(), native as u64 + ENTRY_BYTES);
        assert_eq!(
            ledger.used().unwrap(),
            (before.0 + native as u64 + ENTRY_BYTES, before.1 + 1)
        );
        drop(fields);
        assert_eq!(ledger.used().unwrap(), before);
    }
    #[test]
    fn private_input_locator_preserves_all_bits_and_rejects_wrong_column_kind_or_ccsid() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let metadata = metadata(965, 0xf0, 65535, &ledger, &mut work);
        assert_eq!(set(&metadata).shape(), FormatShape::Extended);
        let handle = i32::from_be_bytes([0x80, 0xff, 0, 1]);
        let atom = InputLocatorWire::new(0, LocatorKind::Blob, 65535, &handle);
        let plan = BindingPlan::with_input_locators(
            set(&metadata),
            ParameterShape::Extended,
            &[BindingInput::Locator(atom)],
            &ledger,
            &mut work,
        )
        .unwrap();
        let encoded = plan.encode_owned(&mut work).unwrap();
        assert_eq!(&encoded.row_raw().expose()[22..], &[0x80, 0xff, 0, 1]);
        assert_eq!(plan.source_native(0).unwrap().sql_type(), 965);
        assert_eq!(plan.outbound_native(0).unwrap().sql_type(), 961);
        for atom in [
            InputLocatorWire::new(1, LocatorKind::Blob, 65535, &handle),
            InputLocatorWire::new(0, LocatorKind::Clob, 65535, &handle),
            InputLocatorWire::new(0, LocatorKind::Blob, 37, &handle),
        ] {
            let before = ledger.used().unwrap();
            assert_eq!(
                BindingPlan::with_input_locators(
                    set(&metadata),
                    ParameterShape::Extended,
                    &[BindingInput::Locator(atom)],
                    &ledger,
                    &mut work
                )
                .unwrap_err()
                .kind(),
                Kind::WrongOwner
            );
            assert_eq!(ledger.used().unwrap(), before);
        }
    }
    #[test]
    fn typed_request_overlays_set_output_bit_and_recheck_stride_marker_value_and_backing_caps() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let metadata = metadata(497, 0xf2, 0, &ledger, &mut work);
        let value = SqlValue::signed32(42, 0, &ledger, &mut work).unwrap();
        let target = StatementTarget {
            instance: 0,
            handle: WireHandle::new(7),
        };
        for shape in [ParameterShape::Original, ParameterShape::Extended] {
            let plan = BindingPlan::new(
                set(&metadata),
                shape,
                &[Binding::Value(&value)],
                &ledger,
                &mut work,
            )
            .unwrap();
            let encoded = plan.encode_owned(&mut work).unwrap();
            let request = StatementRequest::execute(target, StatementKind::Call, false)
                .with_marker(WireHandle::new(11), encoded.marker_row(&mut work).unwrap())
                .unwrap();
            let mut out = [0; 200];
            let size = request.encode_into(&mut out, &mut work).unwrap();
            assert_eq!(&out[20..24], &0x86000000u32.to_be_bytes());
            assert_eq!(&out[36..38], &11u16.to_be_bytes());
            assert!(size > 80);
            assert_eq!(
                &out[67..69],
                &(if shape == ParameterShape::Original {
                    0x3811u16
                } else {
                    0x381f
                })
                .to_be_bytes()
            );
            let descriptor = StatementRequest::descriptor_change(
                target,
                WireHandle::new(11),
                encoded.descriptor_overlay(&mut work).unwrap(),
            );
            let written = descriptor.encode_into(&mut out, &mut work).unwrap();
            assert_eq!(&out[20..24], &0x80000000u32.to_be_bytes());
            assert_eq!(
                &out[44..46],
                &(if shape == ParameterShape::Original {
                    0x3801u16
                } else {
                    0x381e
                })
                .to_be_bytes()
            );
            assert_eq!(&out[46..written], encoded.descriptor_raw().expose());
            let mut small = DatabaseLimits::default().settings();
            small.set(Resource::RowBytes, 4);
            small.set(Resource::ValueBytes, 4);
            small.set(Resource::ChunkBytes, 4);
            let mut tiny_session = WorkBudget::new(DatabaseLimits::new(small).unwrap());
            let mut tiny_execution = tiny_session.execution();
            let mut tiny = tiny_execution.operation(&mut tiny_session).unwrap();
            request.encoded_len(&mut tiny).unwrap();
            let mut small = DatabaseLimits::default().settings();
            small.set(Resource::ValueBytes, 3);
            small.set(Resource::ChunkBytes, 3);
            let mut tiny_session = WorkBudget::new(DatabaseLimits::new(small).unwrap());
            let mut tiny_execution = tiny_session.execution();
            let mut tiny = tiny_execution.operation(&mut tiny_session).unwrap();
            let mut out = [0xa5; 200];
            assert_eq!(
                request.encode_into(&mut out, &mut tiny).unwrap_err().kind(),
                Kind::Limit
            );
            assert_eq!(out, [0xa5; 200]);
            assert_eq!(
                descriptor.encoded_len(&mut tiny).unwrap_err().kind(),
                Kind::Limit
            );
        }
        let body = [0u8; 3];
        let row = MarkerRow::bounded(&body, false, 2, 3, 2, false, &mut work)
            .unwrap()
            .with_backing_capacity(512, &work)
            .unwrap();
        let request = StatementRequest::execute(target, StatementKind::Change, false)
            .with_marker(WireHandle::new(1), row)
            .unwrap();
        let mut small = DatabaseLimits::default().settings();
        small.set(Resource::FrameBytes, 256);
        let mut tiny_session = WorkBudget::new(DatabaseLimits::new(small).unwrap());
        let mut tiny_execution = tiny_session.execution();
        let mut tiny = tiny_execution.operation(&mut tiny_session).unwrap();
        assert_eq!(
            request.encoded_len(&mut tiny).unwrap_err().kind(),
            Kind::Limit
        );
        let row = MarkerRow::bounded(&body, false, 2, 3, 2, false, &mut work).unwrap();
        let request = StatementRequest::execute(target, StatementKind::Change, false)
            .with_marker(WireHandle::new(1), row)
            .unwrap();
        let mut small = DatabaseLimits::default().settings();
        small.set(Resource::Markers, 1);
        let mut tiny_session = WorkBudget::new(DatabaseLimits::new(small).unwrap());
        let mut tiny_execution = tiny_session.execution();
        let mut tiny = tiny_execution.operation(&mut tiny_session).unwrap();
        assert_eq!(
            request.encoded_len(&mut tiny).unwrap_err().kind(),
            Kind::Limit
        );
    }
}
