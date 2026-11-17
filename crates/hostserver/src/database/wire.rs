//! SQL fixed-frame facts: ACS DBBaseRequestDS/DBSQLRequestDS/DBBaseReplyDS/DBReplyRequestedDS,
//! native-hostserver-database F2/F3/F4/F45/F46. Shared wire owns the common20-byte and inclusive LL/CP rules.
//! A transport must admit Header::decode_prefix and OperationWork::frame before receiving a body.
//! This pure parser charges parsing/allocation work only; it never counts a physical receive twice.
use super::{
    cell::{RawBackingKind, RawRegion},
    error::{DatabaseError, DatabaseErrorKind as Kind, Result},
    limits::{DatabaseLimits, OperationWork, Resource, RetainedLedger, RetentionLease},
};
use crate::{
    error::{Error as WireError, ErrorKind as WireErrorKind},
    limits::WireLimits,
    wire::{FrameView, Header, HeaderFields, encode_frame_into, encoded_frame_len},
};
use std::{fmt, mem::size_of, num::NonZeroU32, ops::Range};
use zeroize::Zeroizing;

const SERVER: u16 = 0xE004;
const REPLY: u16 = 0x2800;
const FIXED: usize = 40;
const TEMPLATE: usize = 20;

/// Protocol-generic request fields; operation-specific meanings and resource capability checks
/// belong to later typed builders/client owners. Reserved SQL bytes24..28 remain zero.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct RequestFields {
    pub attributes: u16,
    pub instance: u32,
    pub function_id: u16,
    pub bitmap: u32,
    pub rpb: u16,
    pub based_on_ors: u16,
    pub descriptor: u16,
}
/// Borrowed raw CPs are a bounded protocol primitive, not a SQL coercion or legacy adapter.
/// No payload allocation or ownership transfer occurs until encode_owned; caller storage remains borrowed.
pub struct RequestPlan<'a> {
    fields: RequestFields,
    parameters: &'a [(u16, &'a [u8])],
}
impl<'a> RequestPlan<'a> {
    /// Count every complete CP and the SQL fixed region before admitting the immutable plan.
    pub fn new(
        fields: RequestFields,
        parameters: &'a [(u16, &'a [u8])],
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        let plan = Self { fields, parameters };
        plan.encoded_len(work)?;
        Ok(plan)
    }
    /// Recheck current work/policy before emit; duplicates and empty CPs count independently.
    pub fn encoded_len(&self, work: &mut OperationWork<'_>) -> Result<usize> {
        let limits = wire_limits(work.limits(), RawBackingKind::Frame)?;
        let template = self.template()?;
        let length = encoded_frame_len(&template, self.parameters, limits).map_err(wire_error)?;
        work.limits()
            .check(Resource::LogicalCodepoints, self.parameters.len())?;
        charge(work, length)?;
        Ok(length)
    }
    /// Complete all length/count/work checks before writing; correlation is initially zero.
    pub fn encode_into(&self, out: &mut [u8], work: &mut OperationWork<'_>) -> Result<usize> {
        let length = self.encoded_len(work)?;
        if out.len() < length {
            return Err(Kind::OutputTooSmall.into());
        }
        // The common emitter validates CP lengths again before its full output traversal.
        charge(work, length.checked_mul(2).ok_or(Kind::Overflow)?)?;
        let limits = wire_limits(work.limits(), RawBackingKind::Frame)?;
        let template = self.template()?;
        encode_frame_into(self.header(), &template, self.parameters, out, limits)
            .map_err(wire_error)
    }
    /// Precharge native owner/requested bytes before reserve and actual extra capacity before emit.
    pub fn encode_owned(
        &self,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<OwnedRequest> {
        let length = self.encoded_len(work)?;
        let requested = size_of::<OwnedRequest>()
            .checked_add(length)
            .ok_or(Kind::Overflow)?;
        let mut lease = ledger.lease(requested, 1)?;
        charge(work, requested)?;
        let mut bytes = Zeroizing::new(Vec::new());
        bytes
            .try_reserve_exact(length)
            .map_err(|_| Kind::Allocation)?;
        work.limits()
            .check(Resource::FrameBytes, bytes.capacity())?;
        let extra = bytes.capacity().checked_sub(length).ok_or(Kind::Internal)?;
        lease.grow(extra)?;
        charge(work, extra)?;
        bytes.resize(length, 0);
        self.encode_into(&mut bytes, work)?;
        Ok(OwnedRequest {
            bytes,
            correlation: 0,
            lease,
        })
    }
    /// The same Source RPB is copied into three positions; these are not three invented resource IDs.
    fn template(&self) -> Result<[u8; TEMPLATE]> {
        let count = u16::try_from(self.parameters.len()).map_err(|_| Kind::Limit)?;
        let mut template = [0; TEMPLATE];
        template[..4].copy_from_slice(&self.fields.bitmap.to_be_bytes());
        for offset in [8, 10, 14] {
            template[offset..offset + 2].copy_from_slice(&self.fields.rpb.to_be_bytes());
        }
        template[12..14].copy_from_slice(&self.fields.based_on_ors.to_be_bytes());
        template[16..18].copy_from_slice(&self.fields.descriptor.to_be_bytes());
        template[18..20].copy_from_slice(&count.to_be_bytes());
        Ok(template)
    }
    /// Share the common encoder while fixing SQL service and initial correlation.
    fn header(&self) -> HeaderFields {
        HeaderFields {
            attributes: self.fields.attributes,
            server_id: SERVER,
            instance: self.fields.instance,
            correlation: 0,
            request_id: self.fields.function_id,
        }
    }
}
/// Secret request with no general mutable body access; bytes erase before the lease is released.
/// ```compile_fail
/// use ts5250_hostserver::database::wire::OwnedRequest;
/// fn duplicate(request: &OwnedRequest) -> OwnedRequest { request.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::wire::OwnedRequest;
/// fn serialize(request: &OwnedRequest) { let _ = serde_json::to_string(request); }
/// ```
pub struct OwnedRequest {
    bytes: Zeroizing<Vec<u8>>,
    correlation: u32,
    lease: RetentionLease,
}
impl OwnedRequest {
    /// Explicitly borrow the preencoded request; the pure type sends nothing.
    pub fn expose(&self) -> &[u8] {
        &self.bytes
    }
    /// Bind once to a nonzero caller-selected correlation, with no allocation or payload mutability.
    /// A future client must choose/correlate this value before its write lease begins.
    pub fn bind_correlation(
        &mut self,
        correlation: NonZeroU32,
        work: &mut OperationWork<'_>,
    ) -> Result<()> {
        if self.correlation != 0 {
            return Err(Kind::Busy.into());
        }
        work.charge(4)?;
        self.bytes[12..16].copy_from_slice(&correlation.get().to_be_bytes());
        self.correlation = correlation.get();
        Ok(())
    }
    /// Inspect the exact initial/bound correlation metadata.
    pub const fn correlation(&self) -> u32 {
        self.correlation
    }
    /// Inspect actual retained backing capacity for future client admission.
    pub fn storage_capacity(&self) -> usize {
        self.bytes.capacity()
    }
    /// Inspect native request/header plus actual backing charge including entry overhead.
    pub fn charge(&self) -> u64 {
        self.lease.charged_bytes()
    }
}

struct ParameterIndex {
    code_point: u16,
    range: Range<usize>,
}
/// Borrowed CP view: repeated/unknown/empty entries retain wire order and exact payload bytes.
/// ```compile_fail
/// use ts5250_hostserver::database::wire::ReplyEnvelope;
/// fn detached(reply: ReplyEnvelope) -> &'static [u8] { reply.parameter(0).unwrap().expose() }
/// ```
pub struct CodePointRef<'a> {
    code_point: u16,
    bytes: &'a [u8],
}
impl<'a> CodePointRef<'a> {
    /// Inspect the raw protocol CP number; a direction/operation-specific consumer assigns meaning.
    pub const fn code_point(&self) -> u16 {
        self.code_point
    }
    /// Explicitly borrow payload bytes without formatting or last-wins lookup.
    pub fn expose(&self) -> &'a [u8] {
        self.bytes
    }
}
/// Validated SQL reply owning a raw view and a bounded ordered CP index.
/// Unknown header bits/template bytes and CPs remain in raw storage. No count is inferred from+30.
/// ```compile_fail
/// use ts5250_hostserver::database::wire::ReplyEnvelope;
/// fn duplicate(reply: &ReplyEnvelope) -> ReplyEnvelope { reply.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::wire::ReplyEnvelope;
/// fn serialize(reply: &ReplyEnvelope) { let _ = serde_json::to_string(reply); }
/// ```
pub struct ReplyEnvelope {
    raw: RawRegion,
    parameters: Vec<ParameterIndex>,
    header: Header,
    lease: RetentionLease,
}
impl ReplyEnvelope {
    /// Require one exact frame and all valid LL/CPs before returning any parameter to a consumer.
    /// Physical receive admission/frame counting is the caller's earlier responsibility; parsing never calls frame().
    /// Old/RLE compression needs an explicit negotiated mode in the later compression layer; no guessing here.
    pub fn parse(raw: &RawRegion, work: &mut OperationWork<'_>) -> Result<Self> {
        let limits = wire_limits(work.limits(), raw.backing_kind())?;
        charge(work, raw.len())?;
        let frame = FrameView::parse_exact(raw.expose(), limits).map_err(wire_error)?;
        let header = frame.header();
        if header.server_id() != SERVER || header.request_id() != REPLY {
            return Err(Kind::UnexpectedReply.into());
        }
        if header.template_length() != TEMPLATE as u16 {
            return Err(Kind::InvalidFrame.into());
        }
        let template = frame.expose_template();
        let flags = u16::from_be_bytes(template[..2].try_into().expect("SQL template width"));
        let compression =
            u32::from_be_bytes(template[4..8].try_into().expect("SQL template width"));
        if flags & 1 != 0 || compression & 0x8000_0000 != 0 {
            return Err(Kind::UnsupportedCompression.into());
        }
        let parameters = frame.parameters().map_err(wire_error)?;
        let count = parameters.len();
        work.limits().check(Resource::LogicalCodepoints, count)?;
        let requested_index = count
            .checked_mul(size_of::<ParameterIndex>())
            .ok_or(Kind::Overflow)?;
        let requested = size_of::<Self>()
            .checked_add(requested_index)
            .ok_or(Kind::Overflow)?;
        let mut lease = raw.ledger().lease(requested, 1)?;
        charge(work, requested)?;
        let mut index = Vec::new();
        index
            .try_reserve_exact(count)
            .map_err(|_| Kind::Allocation)?;
        work.limits()
            .check(Resource::LogicalCodepoints, index.capacity())?;
        let actual = index
            .capacity()
            .checked_mul(size_of::<ParameterIndex>())
            .ok_or(Kind::Overflow)?;
        let extra = actual.checked_sub(requested_index).ok_or(Kind::Internal)?;
        lease.grow(extra)?;
        charge(work, extra)?;
        // Iteration reads every LL/CP header again; native index writes were admitted with its capacity.
        charge(work, raw.len())?;
        for parameter in parameters {
            let start = parameter.data_offset();
            let end = start
                .checked_add(parameter.expose_data().len())
                .ok_or(Kind::Overflow)?;
            index.push(ParameterIndex {
                code_point: parameter.code_point(),
                range: start..end,
            });
        }
        let raw = raw.record_slice(0, raw.len(), work)?;
        Ok(Self {
            raw,
            parameters: index,
            header,
            lease,
        })
    }
    /// Inspect the validated common header without assigning SQL operation/result semantics.
    pub const fn header(&self) -> Header {
        self.header
    }
    /// Explicitly borrow the complete original frame, including unknown template bits and CP tails.
    pub fn raw(&self) -> &RawRegion {
        &self.raw
    }
    /// Explicitly borrow all twenty SQL-template bytes; no unknown field is discarded.
    pub fn template(&self) -> &[u8] {
        &self.raw.expose()[20..FIXED]
    }
    /// Inspect the unmodified SQL flag word; unsupported known compression bits were rejected.
    pub fn flags(&self) -> u16 {
        u16::from_be_bytes(
            self.template()[..2]
                .try_into()
                .expect("validated SQL template"),
        )
    }
    /// Inspect the opaque unmodified word at+24; lower bits are not invented CP/result counts.
    pub fn compression_word(&self) -> u32 {
        u32::from_be_bytes(
            self.template()[4..8]
                .try_into()
                .expect("validated SQL template"),
        )
    }
    /// Preserve Source's getter position without assuming host echo, operation identity, or result count.
    pub fn return_data_function_id_opaque(&self) -> u16 {
        u16::from_be_bytes(
            self.template()[10..12]
                .try_into()
                .expect("validated SQL template"),
        )
    }
    /// Inspect host error class independently from SQLCA diagnostics.
    pub fn error_class(&self) -> u16 {
        u16::from_be_bytes(
            self.template()[14..16]
                .try_into()
                .expect("validated SQL template"),
        )
    }
    /// Inspect exact host return-code bits independently from SQLCA SQLCode.
    pub fn return_code_bits(&self) -> u32 {
        u32::from_be_bytes(
            self.template()[16..20]
                .try_into()
                .expect("validated SQL template"),
        )
    }
    /// Interpret the same return-code bits as signed32 without narrowing or normalization.
    pub fn return_code(&self) -> i32 {
        self.return_code_bits() as i32
    }
    /// Inspect actual validated CP entries; duplicates and empty payloads each count once.
    pub fn parameter_count(&self) -> usize {
        self.parameters.len()
    }
    /// Borrow one entry by wire index; no code-point-keyed last-wins map is provided.
    pub fn parameter(&self, index: usize) -> Option<CodePointRef<'_>> {
        self.parameters.get(index).map(|entry| CodePointRef {
            code_point: entry.code_point,
            bytes: &self.raw.expose()[entry.range.clone()],
        })
    }
    /// Borrow all entries in wire order without copying payload bytes.
    pub fn parameters(&self) -> impl ExactSizeIterator<Item = CodePointRef<'_>> + '_ {
        self.parameters.iter().map(|entry| CodePointRef {
            code_point: entry.code_point,
            bytes: &self.raw.expose()[entry.range.clone()],
        })
    }
    /// Retain a protocol record after this envelope drops. It remains bounded by its backing kind,
    /// not scalar ValueBytes; every new record owner pays a same-ledger view/header charge.
    pub fn retain_parameter(
        &self,
        index: usize,
        work: &mut OperationWork<'_>,
    ) -> Result<Option<RawRegion>> {
        self.parameters
            .get(index)
            .map(|entry| {
                self.raw
                    .record_slice(entry.range.start, entry.range.len(), work)
            })
            .transpose()
    }
    /// Inspect the envelope/native-index charge, separate from its shared raw view/backing.
    pub fn index_charge(&self) -> u64 {
        self.lease.charged_bytes()
    }
}

/// Keep SQL cap conversion local while reusing the common parser's exact frame/LLCP validation.
fn wire_limits(limits: &DatabaseLimits, kind: RawBackingKind) -> Result<WireLimits> {
    let resource = match kind {
        RawBackingKind::Frame => Resource::FrameBytes,
        RawBackingKind::Expanded => Resource::ExpandedBytes,
        RawBackingKind::Row => Resource::RowBytes,
    };
    let frame = usize::try_from(limits.get(resource)).map_err(|_| Kind::Overflow)?;
    if frame < FIXED {
        return Err(Kind::Limit.into());
    }
    let parameters =
        u16::try_from(limits.get(Resource::LogicalCodepoints)).map_err(|_| Kind::Overflow)?;
    let diagnostics =
        u16::try_from(limits.get(Resource::Diagnostics)).map_err(|_| Kind::Overflow)?;
    WireLimits::new(frame, parameters, diagnostics).map_err(wire_error)
}
/// Preserve closed local causes; common framing failures never retain source bytes or format errors.
fn wire_error(error: WireError) -> DatabaseError {
    match error.kind() {
        WireErrorKind::FrameLimit
        | WireErrorKind::ParameterLimit
        | WireErrorKind::DiagnosticLimit => Kind::Limit,
        WireErrorKind::AllocationFailed => Kind::Allocation,
        WireErrorKind::InvalidLimit => Kind::InvalidInput,
        _ => Kind::InvalidFrame,
    }
    .into()
}
/// Bounded lengths use checked native-width conversion before hierarchical work admission.
fn charge(work: &mut OperationWork<'_>, amount: usize) -> Result<()> {
    work.charge(u64::try_from(amount).map_err(|_| Kind::Overflow)?)
}
macro_rules! redacted { ($($name:ty),*) => { $(
    impl fmt::Debug for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL wire { redacted }") } }
    impl fmt::Display for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL wire { redacted }") } }
)* }; }
redacted!(
    RequestFields,
    RequestPlan<'_>,
    OwnedRequest,
    ReplyEnvelope,
    CodePointRef<'_>
);
