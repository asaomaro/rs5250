//! Operation-local SQL requests: DBSQLRequestDS/DBSQLRPBDS/DBSQLDescriptorDS and
//! DBSQLResultSetDS facts, native-hostserver-database research F48 and decisions D12.
//! Text owns one prefixed encoded allocation; plans borrow it and use erased stack CP scratch.
//! Wire IDs describe protocol fields only. Registry ownership, authorization and delivery are later layers.
use super::{
    error::{DatabaseError, DatabaseErrorKind as Kind, Result},
    limits::{OperationWork, Resource, RetainedLedger, RetentionLease},
    wire::{OwnedRequest, RequestFields, RequestPlan},
};
use std::{fmt, mem::size_of};
use ts5250_ebcdic::strict::{StrictCodec, StrictError};
use zeroize::Zeroizing;

/// Caller-selected SQL representation; Extended is never selected by silently promoting Short.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMode {
    Short,
    Extended,
}
/// Secret encoded SQL, with no retained copy of caller UTF8 and no mutable/extraction API.
/// ```compile_fail
/// use ts5250_hostserver::database::request::SqlText;
/// fn duplicate(text: &SqlText) -> SqlText { text.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::request::SqlText;
/// fn serialize(text: &SqlText) { let _ = serde_json::to_string(text); }
/// ```
pub struct SqlText {
    payload: EncodedText,
    mode: TextMode,
}
impl SqlText {
    /// Encode strict text once, checking UTF8, host byte, frame, retention and traversal budgets.
    pub fn new(
        text: &str,
        ccsid: u16,
        mode: TextMode,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Ok(Self {
            payload: EncodedText::new(text, ccsid, mode, ledger, work)?,
            mode,
        })
    }
    /// Admit this already encoded allocation into the consuming session without recoding or copying SQL.
    #[cfg(feature = "client")]
    pub(crate) fn into_ledger(
        mut self,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        self.payload.recheck(work)?;
        if ledger.capacity_limit() != work.limits().get(Resource::RetainedBytes) {
            return Err(Kind::WrongOwner.into());
        }
        work.limits().check(
            Resource::FrameBytes,
            self.payload
                .bytes
                .capacity()
                .checked_add(46)
                .ok_or(Kind::Overflow)?,
        )?;
        let charged = size_of::<Self>()
            .checked_add(self.payload.bytes.capacity())
            .ok_or(Kind::Overflow)?;
        charge(work, charged)?;
        if !self.payload.lease.same_domain(ledger) {
            // The target is fully admitted while the source charge still protects the same allocation.
            let requested = size_of::<Self>()
                .checked_add(self.payload.bytes.len())
                .ok_or(Kind::Overflow)?;
            let mut lease = ledger.lease(requested, 1)?;
            lease.grow(
                self.payload
                    .bytes
                    .capacity()
                    .checked_sub(self.payload.bytes.len())
                    .ok_or(Kind::Internal)?,
            )?;
            self.payload.lease = lease;
        }
        Ok(self)
    }
    /// Extended SQL text has a separate Source version gate; byte content never chooses the mode.
    #[cfg(feature = "client")]
    pub(crate) const fn mode(&self) -> TextMode {
        self.mode
    }
    /// Explicitly borrow the complete CCSID/byte-length-prefixed payload.
    pub fn expose(&self) -> &[u8] {
        &self.payload.bytes
    }
    /// Inspect actual retained encoded storage capacity.
    pub fn storage_capacity(&self) -> usize {
        self.payload.bytes.capacity()
    }
    /// Inspect native owner, backing capacity and entry charge.
    pub fn charge(&self) -> u64 {
        self.payload.lease.charged_bytes()
    }
}
/// Opaque short protocol name: no SQL identifier parsing, case folding or trimming occurs.
pub struct SqlName {
    payload: EncodedText,
}
impl SqlName {
    /// Strictly encode caller text using the Source short-string byte boundary.
    pub fn new(
        text: &str,
        ccsid: u16,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        Ok(Self {
            payload: EncodedText::new(text, ccsid, TextMode::Short, ledger, work)?,
        })
    }
    /// Explicitly borrow the CCSID/length-prefixed opaque name.
    pub fn expose(&self) -> &[u8] {
        &self.payload.bytes
    }
}
struct EncodedText {
    bytes: Zeroizing<Vec<u8>>,
    lease: RetentionLease,
    utf8_length: usize,
    host_length: usize,
}
impl EncodedText {
    /// Recheck immutable source byte dimensions when an owner enters a different work policy.
    fn recheck(&self, work: &OperationWork<'_>) -> Result<()> {
        work.limits()
            .check(Resource::SqlUtf8Bytes, self.utf8_length)?;
        work.limits()
            .check(Resource::SqlHostBytes, self.host_length)
    }
    /// Prefix and encoded bytes share one admitted allocation, avoiding an unaccounted join buffer.
    fn new(
        text: &str,
        ccsid: u16,
        mode: TextMode,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        work.limits().check(Resource::SqlUtf8Bytes, text.len())?;
        let codec = StrictCodec::new(u32::from(ccsid)).map_err(text_error)?;
        charge(work, text.len())?;
        let length = codec.encoded_len(text).map_err(text_error)?;
        work.limits().check(Resource::SqlHostBytes, length)?;
        let (prefix, maximum) = match mode {
            TextMode::Short => (4usize, 65535usize),
            TextMode::Extended => (6, 2 << 20),
        };
        if length > maximum {
            return Err(Kind::InvalidLength.into());
        }
        let total = prefix.checked_add(length).ok_or(Kind::Overflow)?;
        work.limits().check(
            Resource::FrameBytes,
            total.checked_add(46).ok_or(Kind::Overflow)?,
        )?;
        // SqlText includes mode metadata; use the larger public owner for both owner forms.
        let requested = size_of::<SqlText>()
            .checked_add(total)
            .ok_or(Kind::Overflow)?;
        let mut lease = ledger.lease(requested, 1)?;
        charge(work, requested)?;
        let mut bytes = Zeroizing::new(Vec::new());
        bytes
            .try_reserve_exact(total)
            .map_err(|_| Kind::Allocation)?;
        let extra = bytes.capacity().checked_sub(total).ok_or(Kind::Internal)?;
        work.limits().check(
            Resource::FrameBytes,
            bytes.capacity().checked_add(46).ok_or(Kind::Overflow)?,
        )?;
        lease.grow(extra)?;
        charge(work, extra)?;
        // StrictCodec::encode_into performs a validation pass followed by an emit pass.
        charge(
            work,
            text.len()
                .checked_mul(2)
                .and_then(|n| n.checked_add(length))
                .ok_or(Kind::Overflow)?,
        )?;
        bytes.resize(total, 0);
        bytes[..2].copy_from_slice(&ccsid.to_be_bytes());
        match mode {
            TextMode::Short => bytes[2..4].copy_from_slice(&(length as u16).to_be_bytes()),
            TextMode::Extended => bytes[2..6].copy_from_slice(&(length as u32).to_be_bytes()),
        }
        let written = codec
            .encode_into(text, &mut bytes[prefix..])
            .map_err(text_error)?;
        if written != length {
            return Err(Kind::Internal.into());
        }
        Ok(Self {
            bytes,
            lease,
            utf8_length: text.len(),
            host_length: length,
        })
    }
}
/// Caller declares semantics. SQL words never choose a classification or connection operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum StatementKind {
    Change = 1,
    Query = 2,
    Call = 3,
}
impl StatementKind {
    /// Reject Undetermined, Connect and unknown Source classifications explicitly.
    pub fn from_wire(value: u16) -> Result<Self> {
        match value {
            1 => Ok(Self::Change),
            2 => Ok(Self::Query),
            3 => Ok(Self::Call),
            _ => Err(Kind::UnsupportedCapability.into()),
        }
    }
}
/// Low-level opaque protocol number, with no session identity or remote authority.
#[derive(Clone, Copy)]
pub struct WireHandle(u16);
impl WireHandle {
    /// Preserve all wire bits; normal RPB allocation and lifetime belong to Registry.
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    /// Inspect the raw protocol number.
    pub const fn get(self) -> u16 {
        self.0
    }
}
/// Statement wire context is separate from bootstrap/control constructors.
#[derive(Clone, Copy)]
pub struct StatementTarget {
    pub instance: u32,
    pub handle: WireHandle,
}
/// Opaque borrowed server job bytes for a separate control connection; not a cancel capability.
/// No payload is copied or retained here; only per-emission stack scratch holds a prefixed copy.
/// ```compile_fail
/// use ts5250_hostserver::database::{request::CancelJob, limits::OperationWork};
/// fn detached(work: &mut OperationWork<'_>) -> CancelJob<'static> {
///     let bytes = [0xc1; 26];
///     CancelJob::new(37, &bytes, work).unwrap()
/// }
/// ```
pub struct CancelJob<'a> {
    ccsid: u16,
    bytes: &'a [u8; 26],
}
impl<'a> CancelJob<'a> {
    /// Preserve exactly 26 encoded host bytes, including padding and case.
    pub fn new(ccsid: u16, bytes: &'a [u8], work: &mut OperationWork<'_>) -> Result<Self> {
        let codec = StrictCodec::new(u32::from(ccsid)).map_err(text_error)?;
        let bytes: &[u8; 26] = bytes.try_into().map_err(|_| Kind::InvalidLength)?;
        charge(work, 26)?;
        codec.decoded_len(bytes).map_err(text_error)?;
        Ok(Self { ccsid, bytes })
    }
    /// Explicitly borrow the unchanged encoded host job bytes.
    pub fn expose(&self) -> &'a [u8; 26] {
        self.bytes
    }
}
/// RPB operations have distinct function IDs and based-on CP semantics.
#[derive(Clone, Copy)]
pub enum RpbOperation {
    Create,
    CreateBasedOn(WireHandle),
    Delete,
    Change,
    Reset,
}
/// Source open attribute bytes are explicit; cursor scroll remains forward-only asensitive.
#[derive(Clone, Copy)]
pub enum OpenAttributes {
    ReadOnly,
    All,
}
/// Close reuse bytes are explicit protocol values, not Rust booleans.
#[derive(Clone, Copy)]
pub enum Reuse {
    No,
    Yes,
    ResultSet,
}
/// Positive bounded blocking count, independent of signed scroll displacement.
#[derive(Clone, Copy)]
pub struct Blocking(u32);
impl Blocking {
    /// Bound server requested rows by the immutable native execution-row policy.
    pub fn new(rows: u32, work: &OperationWork<'_>) -> Result<Self> {
        if rows == 0 || rows > i32::MAX as u32 {
            return Err(Kind::InvalidInput.into());
        }
        work.limits()
            .check(Resource::ExecutionRows, rows as usize)?;
        Ok(Self(rows))
    }
}
/// Additional diagnostics request shape, separate from host RC and SQLCA parsing.
#[derive(Clone, Copy)]
pub enum AdditionalSqlca {
    State,
    FirstText,
    SecondText,
}
/// Transaction operations use control RPB zero and explicit hold-zero semantics.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Transaction {
    Commit,
    Rollback,
}

// T6/T8 alone validate typed semantics. These bounded borrowed overlays are crate-private;
// no public API accepts unvalidated format/row bytes, variable/SQLDA/super formats or locator tokens.
#[allow(dead_code)]
pub(crate) struct FormatOverlay<'a> {
    bytes: &'a [u8],
    extended: bool,
    markers: usize,
    physical_stride: usize,
    max_value: usize,
    backing_capacity: usize,
}
#[allow(dead_code)]
impl<'a> FormatOverlay<'a> {
    /// Only the typed binding producer supplies these immutable descriptor dimensions.
    pub(crate) fn bounded(
        bytes: &'a [u8],
        extended: bool,
        markers: usize,
        physical_stride: usize,
        max_value: usize,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        check_binding_dimensions(bytes.len(), markers, physical_stride, max_value, work)?;
        if bytes.len() < if extended { 16 } else { 8 } {
            return Err(Kind::InvalidLength.into());
        }
        charge(work, bytes.len())?;
        Ok(Self {
            bytes,
            extended,
            markers,
            physical_stride,
            max_value,
            backing_capacity: bytes.len(),
        })
    }
    /// Retain the typed owner's actual backing extent for later request-policy rechecks.
    pub(crate) fn with_backing_capacity(
        mut self,
        capacity: usize,
        work: &OperationWork<'_>,
    ) -> Result<Self> {
        if capacity < self.bytes.len() {
            return Err(Kind::InvalidInput.into());
        }
        work.limits().check(Resource::FrameBytes, capacity)?;
        self.backing_capacity = capacity;
        Ok(self)
    }
}
#[allow(dead_code)]
pub(crate) struct MarkerRow<'a> {
    bytes: &'a [u8],
    extended: bool,
    physical_stride: usize,
    markers: usize,
    max_value: usize,
    output_expected: bool,
    backing_capacity: usize,
}
#[allow(dead_code)]
impl<'a> MarkerRow<'a> {
    /// Framing/indicator bytes use the frame cap; the typed physical stride keeps its row cap.
    pub(crate) fn bounded(
        bytes: &'a [u8],
        extended: bool,
        markers: usize,
        physical_stride: usize,
        max_value: usize,
        output_expected: bool,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        check_binding_dimensions(bytes.len(), markers, physical_stride, max_value, work)?;
        charge(work, bytes.len())?;
        Ok(Self {
            bytes,
            extended,
            markers,
            physical_stride,
            max_value,
            output_expected,
            backing_capacity: bytes.len(),
        })
    }
    /// Retain the typed owner's actual backing extent for later request-policy rechecks.
    pub(crate) fn with_backing_capacity(
        mut self,
        capacity: usize,
        work: &OperationWork<'_>,
    ) -> Result<Self> {
        if capacity < self.bytes.len() {
            return Err(Kind::InvalidInput.into());
        }
        work.limits().check(Resource::FrameBytes, capacity)?;
        self.backing_capacity = capacity;
        Ok(self)
    }
}
/// Borrowed typed payloads can be counted later under a smaller operation policy.
fn check_binding_dimensions(
    body: usize,
    markers: usize,
    stride: usize,
    max_value: usize,
    work: &OperationWork<'_>,
) -> Result<()> {
    work.limits().check(Resource::FrameBytes, body)?;
    work.limits().check(Resource::Markers, markers)?;
    work.limits().check(Resource::RowBytes, stride)?;
    work.limits().check(Resource::ValueBytes, max_value)
}

enum Operation<'a> {
    Prepare {
        text: &'a SqlText,
        kind: StatementKind,
        marker_format: bool,
        name: Option<&'a SqlName>,
    },
    Describe {
        markers: bool,
    },
    Open {
        kind: StatementKind,
        attributes: OpenAttributes,
        format: bool,
        cursor_attributes: bool,
        cursor: Option<&'a SqlName>,
    },
    Execute {
        kind: StatementKind,
        cursor_attributes: bool,
    },
    OpenDescribe {
        cursor_attributes: bool,
    },
    Fetch {
        blocking: Blocking,
    },
    Close {
        reuse: Reuse,
    },
    Rpb {
        operation: RpbOperation,
        names: Option<(&'a SqlName, &'a SqlName)>,
    },
    DescriptorDelete,
    DescriptorChange(FormatOverlay<'a>),
    Sqlca(AdditionalSqlca),
    ResultSetDelete,
    Transaction(Transaction),
    Cancel(&'a CancelJob<'a>),
}
/// Immutable operation plan; per-operation constructors close CP direction and context.
pub struct StatementRequest<'a> {
    instance: u32,
    rpb: u16,
    descriptor: u16,
    operation: Operation<'a>,
    marker: Option<MarkerRow<'a>>,
}
impl<'a> StatementRequest<'a> {
    /// Build prepare-and-describe without a package; marker format is an explicit requested reply.
    pub fn prepare(
        target: StatementTarget,
        text: &'a SqlText,
        kind: StatementKind,
        marker_format: bool,
        name: Option<&'a SqlName>,
    ) -> Self {
        Self::statement(
            target,
            Operation::Prepare {
                text,
                kind,
                marker_format,
                name,
            },
        )
    }
    /// Describe columns or markers without repeating or reclassifying SQL text.
    pub fn describe(target: StatementTarget, markers: bool) -> Self {
        Self::statement(target, Operation::Describe { markers })
    }
    /// Open a forward-only asensitive cursor, explicitly requesting optional reply components.
    pub fn open(
        target: StatementTarget,
        kind: StatementKind,
        attributes: OpenAttributes,
        format: bool,
        cursor_attributes: bool,
        cursor: Option<&'a SqlName>,
    ) -> Self {
        Self::statement(
            target,
            Operation::Open {
                kind,
                attributes,
                format,
                cursor_attributes,
                cursor,
            },
        )
    }
    /// Execute the caller-declared operation without SQL tokenization or implicit transaction handling.
    pub fn execute(target: StatementTarget, kind: StatementKind, cursor_attributes: bool) -> Self {
        Self::statement(
            target,
            Operation::Execute {
                kind,
                cursor_attributes,
            },
        )
    }
    /// CALL first-result open has a distinct CP set; it does not resend kind, hold or bindings.
    pub fn open_describe(target: StatementTarget) -> Self {
        Self::statement(
            target,
            Operation::OpenDescribe {
                cursor_attributes: false,
            },
        )
    }
    /// Subsequent CALL results request cursor attributes only when the final server VRM supports them.
    pub fn next_result(target: StatementTarget, cursor_attributes: bool) -> Self {
        Self::statement(target, Operation::OpenDescribe { cursor_attributes })
    }
    /// Fetch Next only; unsupported scroll modes cannot silently become Next.
    pub fn fetch(target: StatementTarget, blocking: Blocking) -> Self {
        Self::statement(target, Operation::Fetch { blocking })
    }
    /// Request an explicit close acknowledgment, keeping reuse separate from cleanup authority.
    pub fn close(target: StatementTarget, reuse: Reuse) -> Self {
        Self::statement(target, Operation::Close { reuse })
    }
    /// Empty low-level RPB primitive; bytes alone do not establish that a host will accept an unnamed RPB.
    pub fn rpb(target: StatementTarget, operation: RpbOperation) -> Self {
        Self::statement(
            target,
            Operation::Rpb {
                operation,
                names: None,
            },
        )
    }
    /// Create or update Source-style opaque statement/cursor names on an RPB.
    pub fn named_rpb(
        target: StatementTarget,
        operation: RpbOperation,
        statement: &'a SqlName,
        cursor: &'a SqlName,
    ) -> Result<Self> {
        if !matches!(
            operation,
            RpbOperation::Create | RpbOperation::CreateBasedOn(_) | RpbOperation::Change
        ) {
            return Err(Kind::InvalidInput.into());
        }
        Ok(Self::statement(
            target,
            Operation::Rpb {
                operation,
                names: Some((statement, cursor)),
            },
        ))
    }
    /// Delete one descriptor; this pure request cannot establish remote completion.
    pub fn descriptor_delete(target: StatementTarget, descriptor: WireHandle) -> Self {
        Self {
            instance: target.instance,
            rpb: target.handle.get(),
            descriptor: descriptor.get(),
            operation: Operation::DescriptorDelete,
            marker: None,
        }
    }
    /// Request additional SQLCA using SQL server E004 and no CPs.
    pub fn additional_sqlca(target: StatementTarget, detail: AdditionalSqlca) -> Self {
        Self::statement(target, Operation::Sqlca(detail))
    }
    /// Encode result-set deletion; explicit acknowledgment on every host version remains unconfirmed.
    pub fn result_set_delete(target: StatementTarget) -> Self {
        Self::statement(target, Operation::ResultSetDelete)
    }
    /// Commit or roll back with RPB zero and hold zero; bytes alone promise no transaction effect.
    pub fn transaction(instance: u32, operation: Transaction) -> Self {
        Self {
            instance,
            rpb: 0,
            descriptor: 0,
            operation: Operation::Transaction(operation),
            marker: None,
        }
    }
    /// Target the opaque job on a separate control connection; no statement ID is emitted.
    pub fn cancel(instance: u32, job: &'a CancelJob<'a>) -> Self {
        Self {
            instance,
            rpb: 0,
            descriptor: 0,
            operation: Operation::Cancel(job),
            marker: None,
        }
    }
    /// Compose a T6 validated descriptor overlay without a text prefix.
    #[allow(dead_code)]
    pub(crate) fn descriptor_change(
        target: StatementTarget,
        descriptor: WireHandle,
        format: FormatOverlay<'a>,
    ) -> Self {
        Self {
            instance: target.instance,
            rpb: target.handle.get(),
            descriptor: descriptor.get(),
            operation: Operation::DescriptorChange(format),
            marker: None,
        }
    }
    /// T8 may attach validated parameter rows only to operations that consume markers.
    #[allow(dead_code)]
    pub(crate) fn with_marker(
        mut self,
        descriptor: WireHandle,
        row: MarkerRow<'a>,
    ) -> Result<Self> {
        if !matches!(
            self.operation,
            Operation::Open { .. } | Operation::Execute { .. }
        ) {
            return Err(Kind::InvalidInput.into());
        }
        self.descriptor = descriptor.get();
        self.marker = Some(row);
        Ok(self)
    }
    /// Count under the current policy without allocating or retaining encoded scratch.
    pub fn encoded_len(&self, work: &mut OperationWork<'_>) -> Result<usize> {
        self.with_plan(work, |plan, work| plan.encoded_len(work))
    }
    /// Complete validation and work admission before changing any caller output byte.
    pub fn encode_into(&self, out: &mut [u8], work: &mut OperationWork<'_>) -> Result<usize> {
        self.with_plan(work, |plan, work| plan.encode_into(out, work))
    }
    /// Use T1's zeroizing retained owner; no alternate frame encoder or hidden join allocation exists.
    pub fn encode_owned(
        &self,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<OwnedRequest> {
        self.with_plan(work, |plan, work| plan.encode_owned(ledger, work))
    }
    /// Bind normal statement fields while preserving control-zero constructors separately.
    fn statement(target: StatementTarget, operation: Operation<'a>) -> Self {
        Self {
            instance: target.instance,
            rpb: target.handle.get(),
            descriptor: 0,
            operation,
            marker: None,
        }
    }
    /// Materialize only fixed stack scalar payloads; all owner text and typed overlays stay borrowed.
    fn with_plan<T>(
        &self,
        work: &mut OperationWork<'_>,
        emit: impl FnOnce(RequestPlan<'_>, &mut OperationWork<'_>) -> Result<T>,
    ) -> Result<T> {
        const N: usize = 12;
        charge(
            work,
            size_of::<[[u8; 4]; N]>()
                + size_of::<[(u16, &[u8]); N]>()
                + size_of::<[(u16, usize); N]>(),
        )?;
        let mut scalar = Zeroizing::new([[0u8; 4]; N]);
        charge(work, 30)?;
        let mut job_payload = Zeroizing::new([0u8; 30]);
        if let Operation::Cancel(job) = &self.operation {
            charge(work, 30)?;
            job_payload[..2].copy_from_slice(&job.ccsid.to_be_bytes());
            job_payload[2..4].copy_from_slice(&26u16.to_be_bytes());
            job_payload[4..].copy_from_slice(job.expose());
        }
        let mut specs = [(0u16, 0usize); N];
        let mut count = 0;
        let mut push = |code: u16, bytes: &[u8]| {
            scalar[count][..bytes.len()].copy_from_slice(bytes);
            specs[count] = (code, bytes.len());
            count += 1;
        };
        let (function_id, mut bitmap) = match &self.operation {
            Operation::Prepare {
                kind,
                marker_format,
                ..
            } => {
                push(0x3812, &(*kind as u16).to_be_bytes());
                push(0x3808, &[0]);
                (
                    0x1803,
                    0x8a00_0000 | if *marker_format { 0x0080_0000 } else { 0 },
                )
            }
            Operation::Describe { markers } => (
                if *markers { 0x1802 } else { 0x1801 },
                0x8200_0000 | if *markers { 0x0080_0000 } else { 0x0800_0000 },
            ),
            Operation::Open {
                kind,
                attributes,
                format,
                cursor_attributes,
                ..
            } => {
                push(
                    0x3809,
                    &[match attributes {
                        OpenAttributes::ReadOnly => 0x80,
                        OpenAttributes::All => 0xf0,
                    }],
                );
                push(0x380d, &[0, 0]);
                push(0x3830, &[0xd5]);
                push(0x3812, &(*kind as u16).to_be_bytes());
                (
                    0x1804,
                    0x8200_0000
                        | if *format { 0x0800_0000 } else { 0 }
                        | if *cursor_attributes { 0x8000 } else { 0 },
                )
            }
            Operation::Execute {
                kind,
                cursor_attributes,
            } => {
                push(0x380d, &[0, 0]);
                push(0x3830, &[0xd5]);
                push(0x3812, &(*kind as u16).to_be_bytes());
                (
                    0x1805,
                    0x8200_0000 | if *cursor_attributes { 0x8000 } else { 0 },
                )
            }
            Operation::OpenDescribe { cursor_attributes } => {
                push(0x3809, &[0x80]);
                push(0x380d, &[0, 0]);
                (
                    0x1804,
                    0x8a00_0000 | if *cursor_attributes { 0x8000 } else { 0 },
                )
            }
            Operation::Fetch { blocking } => {
                push(0x380e, &[0, 0]);
                push(0x380c, &blocking.0.to_be_bytes());
                (0x180b, 0x8600_0000)
            }
            Operation::Close { reuse } => {
                push(
                    0x3810,
                    &[match reuse {
                        Reuse::No => 0xf0,
                        Reuse::Yes => 0xf1,
                        Reuse::ResultSet => 0xf2,
                    }],
                );
                (0x180a, 0x8000_0000)
            }
            Operation::Rpb { operation, .. } => (
                match operation {
                    RpbOperation::Create => 0x1d00,
                    RpbOperation::CreateBasedOn(handle) => {
                        push(0x3800, &handle.get().to_be_bytes());
                        0x1d01
                    }
                    RpbOperation::Delete => 0x1d02,
                    RpbOperation::Change => 0x1d03,
                    RpbOperation::Reset => 0x1d04,
                },
                0x8000_0000,
            ),
            Operation::DescriptorDelete => (0x1e01, 0x8000_0000),
            Operation::DescriptorChange(_) => (0x1e00, 0x8000_0000),
            Operation::Sqlca(detail) => (
                0x1f00,
                match detail {
                    AdditionalSqlca::State => 0x8200_0000,
                    AdditionalSqlca::FirstText => 0xe200_0000,
                    AdditionalSqlca::SecondText => 0xf200_0000,
                },
            ),
            Operation::ResultSetDelete => (0x1f01, 0x8000_0000),
            Operation::Transaction(operation) => {
                push(0x380f, &[0]);
                // Source requests SQLCA for commit; rollback/cancel request the acknowledgment only (F48).
                match operation {
                    Transaction::Commit => (0x1807, 0x8200_0000),
                    Transaction::Rollback => (0x1808, 0x8000_0000),
                }
            }
            Operation::Cancel(_) => (0x1818, 0x8000_0000),
        };
        let mut parameters: [(u16, &[u8]); N] = [(0, &[]); N];
        for index in 0..count {
            parameters[index] = (specs[index].0, &scalar[index][..specs[index].1]);
        }
        let mut borrow = |code, bytes| {
            parameters[count] = (code, bytes);
            count += 1;
        };
        match &self.operation {
            Operation::Prepare { text, name, .. } => {
                text.payload.recheck(work)?;
                borrow(
                    match text.mode {
                        TextMode::Short => 0x3807,
                        TextMode::Extended => 0x3831,
                    },
                    text.expose(),
                );
                if let Some(name) = name {
                    name.payload.recheck(work)?;
                    borrow(0x3806, name.expose());
                }
            }
            Operation::Open {
                cursor: Some(name), ..
            } => {
                name.payload.recheck(work)?;
                borrow(0x380b, name.expose());
            }
            Operation::Rpb {
                names: Some((statement, cursor)),
                ..
            } => {
                statement.payload.recheck(work)?;
                cursor.payload.recheck(work)?;
                borrow(0x3806, statement.expose());
                borrow(0x380b, cursor.expose());
            }
            Operation::DescriptorChange(format) => {
                check_binding_dimensions(
                    format.backing_capacity,
                    format.markers,
                    format.physical_stride,
                    format.max_value,
                    work,
                )?;
                borrow(if format.extended { 0x381e } else { 0x3801 }, format.bytes)
            }
            Operation::Cancel(_) => borrow(0x3826, &job_payload[..]),
            _ => {}
        }
        if let Some(row) = &self.marker {
            // A borrowed row may have been bounded under a larger policy in another operation.
            check_binding_dimensions(
                row.backing_capacity,
                row.markers,
                row.physical_stride,
                row.max_value,
                work,
            )?;
            if row.output_expected {
                bitmap |= 0x0400_0000;
            }
            borrow(if row.extended { 0x381f } else { 0x3811 }, row.bytes);
            borrow(0x3814, &[0, 0]);
        }
        if matches!(self.operation, Operation::Prepare { .. }) {
            parameters[..3].rotate_right(1);
        }
        // A Blocking owner may have been constructed under a different policy; recheck current admission.
        if let Operation::Fetch { blocking } = &self.operation {
            work.limits()
                .check(Resource::ExecutionRows, blocking.0 as usize)?;
        }
        let fields = RequestFields {
            instance: self.instance,
            rpb: self.rpb,
            descriptor: self.descriptor,
            function_id,
            bitmap,
            ..RequestFields::default()
        };
        let plan = RequestPlan::new(fields, &parameters[..count], work)?;
        emit(plan, work)
    }
}
/// Map strict conversion errors without retaining rejected text or codec diagnostic contents.
fn text_error(error: StrictError) -> DatabaseError {
    match error {
        StrictError::Unsupported => Kind::UnsupportedCcsid,
        StrictError::InvalidText | StrictError::Unmappable => Kind::InvalidValue,
        StrictError::OutputTooSmall => Kind::OutputTooSmall,
        StrictError::Overflow => Kind::Overflow,
    }
    .into()
}
/// Convert native lengths before admission into every hierarchical work counter.
fn charge(work: &mut OperationWork<'_>, amount: usize) -> Result<()> {
    work.charge(u64::try_from(amount).map_err(|_| Kind::Overflow)?)
}
macro_rules! redacted { ($($ty:ty),*) => { $(
    impl fmt::Debug for $ty { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL request { redacted }") } }
    impl fmt::Display for $ty { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL request { redacted }") } }
)* }; }
redacted!(
    SqlText,
    SqlName,
    WireHandle,
    StatementTarget,
    CancelJob<'_>,
    RpbOperation,
    OpenAttributes,
    Reuse,
    Blocking,
    AdditionalSqlca,
    Transaction,
    StatementRequest<'_>
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::limits::{DatabaseLimits, WorkBudget};
    #[test]
    fn marker_row_rechecks_current_row_cap_before_count_or_output() {
        let payload = [0xa5; 32];
        let mut source_session = WorkBudget::new(DatabaseLimits::default());
        let mut source_execution = source_session.execution();
        let mut source_work = source_execution.operation(&mut source_session).unwrap();
        let row = MarkerRow::bounded(&payload, true, 2, 8, 4, false, &mut source_work).unwrap();
        let request = StatementRequest::execute(
            StatementTarget {
                instance: 0,
                handle: WireHandle::new(1),
            },
            StatementKind::Change,
            false,
        )
        .with_marker(WireHandle::new(2), row)
        .unwrap();
        let mut settings = DatabaseLimits::default().settings();
        settings.set(Resource::RowBytes, 4);
        settings.set(Resource::ValueBytes, 4);
        settings.set(Resource::ChunkBytes, 4);
        let limits = DatabaseLimits::new(settings).unwrap();
        assert!(limits.get(Resource::FrameBytes) > 100);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        assert_eq!(
            request.encoded_len(&mut work).unwrap_err().kind(),
            Kind::Limit
        );
        let mut out = [0xcc; 100];
        assert_eq!(
            request.encode_into(&mut out, &mut work).unwrap_err().kind(),
            Kind::Limit
        );
        assert_eq!(out, [0xcc; 100]);
    }
    #[test]
    fn bounded_private_overlay_and_row_cps_have_no_string_prefix() {
        let limits = DatabaseLimits::default();
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        for (extended, length, cp) in [(false, 8, 0x3801u16), (true, 16, 0x381e)] {
            let payload = [0xa5; 16];
            let overlay =
                FormatOverlay::bounded(&payload[..length], extended, 0, 0, 0, &mut work).unwrap();
            let request = StatementRequest::descriptor_change(
                StatementTarget {
                    instance: 0,
                    handle: WireHandle::new(0x1122),
                },
                WireHandle::new(0x3344),
                overlay,
            );
            let mut out = [0; 100];
            let written = request.encode_into(&mut out, &mut work).unwrap();
            assert_eq!(written, 46 + length);
            assert_eq!(&out[28..32], &[0x11, 0x22, 0x11, 0x22]);
            assert_eq!(&out[36..38], &[0x33, 0x44]);
            assert_eq!(&out[44..46], &cp.to_be_bytes());
            assert_eq!(&out[46..written], &payload[..length]);
            assert!(
                FormatOverlay::bounded(&payload[..length - 1], extended, 0, 0, 0, &mut work)
                    .is_err()
            );
        }
        let target = StatementTarget {
            instance: 0,
            handle: WireHandle::new(1),
        };
        for (extended, cp) in [(false, 0x3811u16), (true, 0x381f)] {
            let row = MarkerRow::bounded(&[0x10, 0x20, 0x30], extended, 1, 3, 3, false, &mut work)
                .unwrap();
            let request = StatementRequest::execute(target, StatementKind::Change, false)
                .with_marker(WireHandle::new(0x3344), row)
                .unwrap();
            let mut out = [0; 100];
            let length = request.encode_into(&mut out, &mut work).unwrap();
            assert_eq!(length, 80);
            assert_eq!(&out[36..38], &[0x33, 0x44]);
            assert_eq!(&out[67..69], &cp.to_be_bytes());
            assert_eq!(&out[69..72], &[0x10, 0x20, 0x30]);
            assert_eq!(&out[72..80], &[0, 0, 0, 8, 0x38, 0x14, 0, 0]);
        }
        let row = MarkerRow::bounded(&[], false, 0, 0, 0, false, &mut work).unwrap();
        assert!(
            StatementRequest::close(target, Reuse::No)
                .with_marker(WireHandle::new(0x3344), row)
                .is_err()
        );
    }
}

#[cfg(all(test, feature = "client"))]
mod text_transfer_tests {
    use super::*;
    use crate::database::limits::{DatabaseLimits, ENTRY_BYTES, LEDGER_BYTES, WorkBudget};
    fn text(ledger: &RetainedLedger, limits: DatabaseLimits) -> SqlText {
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        SqlText::new("VALUES 1", 1208, TextMode::Short, ledger, &mut work).unwrap()
    }
    #[test]
    fn cross_domain_transfer_keeps_one_allocation_and_releases_only_source_charge() {
        let limits = DatabaseLimits::default();
        let source = RetainedLedger::new(&limits);
        let target = RetainedLedger::new(&limits);
        let mut sql = text(&source, limits.clone());
        let initial_capacity = sql.payload.bytes.capacity();
        sql.payload.bytes.reserve_exact(37);
        sql.payload
            .lease
            .grow(sql.payload.bytes.capacity() - initial_capacity)
            .unwrap();
        assert!(sql.storage_capacity() > sql.expose().len());
        let pointer = sql.expose().as_ptr();
        let charge = sql.charge();
        let actual_fee = (size_of::<SqlText>() + sql.storage_capacity()) as u64;
        assert_eq!(charge, actual_fee + ENTRY_BYTES);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let before = work.used().0;
        let sql = sql.into_ledger(&target, &mut work).unwrap();
        assert_eq!(sql.expose().as_ptr(), pointer);
        assert_eq!(source.used().unwrap(), (LEDGER_BYTES, 0));
        assert_eq!(target.used().unwrap(), (LEDGER_BYTES + charge, 1));
        assert_eq!(work.used().0, before + actual_fee);
        drop(sql);
        assert_eq!(target.used().unwrap(), (LEDGER_BYTES, 0));
    }
    #[test]
    fn same_domain_import_succeeds_at_full_ledger_without_temporary_double_charge() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let sql = text(&ledger, limits.clone());
        let pointer = sql.expose().as_ptr();
        let remaining = ledger.capacity_limit() - ledger.used().unwrap().0;
        let filler = ledger.lease((remaining - ENTRY_BYTES) as usize, 1).unwrap();
        let full = ledger.used().unwrap();
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let sql = sql.into_ledger(&ledger, &mut work).unwrap();
        assert_eq!(sql.expose().as_ptr(), pointer);
        assert_eq!(ledger.used().unwrap(), full);
        drop(filler);
        drop(sql);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    }
    #[test]
    fn target_retention_and_current_actual_capacity_failure_consume_input_and_release_both_domains()
    {
        for full in [false, true] {
            let source_limits = DatabaseLimits::default();
            let source = RetainedLedger::new(&source_limits);
            let mut sql = text(&source, source_limits.clone());
            let old_capacity = sql.payload.bytes.capacity();
            sql.payload.bytes.reserve_exact(128);
            sql.payload
                .lease
                .grow(sql.payload.bytes.capacity() - old_capacity)
                .unwrap();
            let mut settings = source_limits.settings();
            if !full {
                settings.set(Resource::FrameBytes, 64);
            }
            let limits = DatabaseLimits::new(settings).unwrap();
            let target = RetainedLedger::new(&limits);
            let filler = if full {
                Some(
                    target
                        .lease(
                            (target.capacity_limit() - LEDGER_BYTES - ENTRY_BYTES) as usize,
                            1,
                        )
                        .unwrap(),
                )
            } else {
                None
            };
            let before = target.used().unwrap();
            let mut session = WorkBudget::new(limits);
            let mut execution = session.execution();
            let mut work = execution.operation(&mut session).unwrap();
            assert_eq!(
                sql.into_ledger(&target, &mut work).unwrap_err().kind(),
                Kind::Limit
            );
            assert_eq!(target.used().unwrap(), before);
            assert_eq!(source.used().unwrap(), (LEDGER_BYTES, 0));
            drop(filler);
            assert_eq!(target.used().unwrap(), (LEDGER_BYTES, 0));
        }
    }
    #[test]
    fn target_utf8_and_host_dimensions_are_independently_checked_in_same_and_foreign_domains() {
        for same_domain in [false, true] {
            for narrow_utf8 in [false, true] {
                let source_limits = DatabaseLimits::default();
                let source = RetainedLedger::new(&source_limits);
                let mut source_session = WorkBudget::new(source_limits.clone());
                let mut source_execution = source_session.execution();
                let mut source_work = source_execution.operation(&mut source_session).unwrap();
                let sql =
                    SqlText::new("ABCD", 1200, TextMode::Short, &source, &mut source_work).unwrap();
                assert_eq!(&sql.expose()[..4], &[4, 0xb0, 0, 8]);
                let mut settings = source_limits.settings();
                settings.set(
                    if narrow_utf8 {
                        Resource::SqlUtf8Bytes
                    } else {
                        Resource::SqlHostBytes
                    },
                    if narrow_utf8 { 3 } else { 7 },
                );
                let limits = DatabaseLimits::new(settings).unwrap();
                let target = if same_domain {
                    source.clone()
                } else {
                    RetainedLedger::new(&limits)
                };
                let mut session = WorkBudget::new(limits);
                let mut execution = session.execution();
                let mut work = execution.operation(&mut session).unwrap();
                assert_eq!(
                    sql.into_ledger(&target, &mut work).unwrap_err().kind(),
                    Kind::Limit
                );
                assert_eq!(source.used().unwrap(), (LEDGER_BYTES, 0));
                assert_eq!(target.used().unwrap(), (LEDGER_BYTES, 0));
            }
        }
    }
}
