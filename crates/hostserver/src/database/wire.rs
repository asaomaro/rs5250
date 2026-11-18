//! SQL fixed-frame facts: ACS DBBaseRequestDS/DBSQLRequestDS/DBBaseReplyDS/DBReplyRequestedDS,
//! native-hostserver-database F2/F3/F4/F45/F46. Shared wire owns the common20-byte and inclusive LL/CP rules.
//! A transport must admit Header::decode_prefix and OperationWork::frame before receiving a body.
//! This pure parser charges parsing/allocation work only; it never counts a physical receive twice.
//! RLE policy/ownership: 20261117-native-hostserver-database/research.md F50 and
//! 20261117-native-hostserver-database/02-wire-formats/decisions.md D24.
use super::{
    cell::{RawBackingKind, RawRegion},
    error::{DatabaseError, DatabaseErrorKind as Kind, Result},
    limits::{DatabaseLimits, OperationWork, Resource, RetainedLedger, RetentionLease},
    rle::{self, ReplyCompression, RequestCompression, RequestPolicy},
};
use crate::{
    error::{Error as WireError, ErrorKind as WireErrorKind},
    limits::WireLimits,
    wire::{FrameView, Header, HeaderFields, encode_frame_into, encoded_frame_len},
};
use std::{fmt, mem::size_of, num::NonZeroU32, ops::Range, sync::Arc};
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
        OwnedRequest::allocate(length, false, ledger, work, |out, work| {
            self.encode_into(out, work).map(|_| ())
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
    compressed: bool,
    ledger: RetainedLedger,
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
    /// Borrow a policy plan only before binding; an already compressed physical body is not canonical input.
    pub fn encoding(
        &self,
        policy: RequestPolicy,
        work: &mut OperationWork<'_>,
    ) -> Result<RequestEncoding<'_>> {
        self.check_canonical(work)?;
        charge(work, 1)?;
        Ok(RequestEncoding {
            request: self,
            policy,
        })
    }
    /// Inspect the selected physical encoding without exposing mutable request bytes.
    pub const fn is_compressed(&self) -> bool {
        self.compressed
    }
    /// Recheck canonical frame size and logical CP count even when a smaller physical wrapper would fit.
    fn check_canonical(&self, work: &OperationWork<'_>) -> Result<()> {
        if self.correlation != 0 {
            return Err(Kind::Busy.into());
        }
        if self.compressed {
            return Err(Kind::UnsupportedCompression.into());
        }
        work.limits().check(
            Resource::FrameBytes,
            self.bytes.capacity().max(self.bytes.len()),
        )?;
        // Only private request builders create this header and correlation binding cannot change it.
        // Request +38 is the logical CP count; reply +38 is part of its return code instead.
        let count = usize::from(u16::from_be_bytes([self.bytes[38], self.bytes[39]]));
        work.limits().check(Resource::LogicalCodepoints, count)
    }
    /// All request owners use one allocation kernel, admitting inline fields and actual capacity first.
    fn allocate(
        length: usize,
        compressed: bool,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
        fill: impl FnOnce(&mut [u8], &mut OperationWork<'_>) -> Result<()>,
    ) -> Result<Self> {
        work.limits().check(Resource::FrameBytes, length)?;
        let requested = size_of::<Self>()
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
        fill(&mut bytes, work)?;
        Ok(Self {
            bytes,
            correlation: 0,
            compressed,
            ledger: ledger.clone(),
            lease,
        })
    }
}

/// Explicit policy stage borrowing an already paid canonical owner; no hidden join buffer is allocated.
/// ```compile_fail
/// use ts5250_hostserver::database::{wire::{OwnedRequest, RequestEncoding}, limits::OperationWork, rle::RequestPolicy};
/// fn detached(request: OwnedRequest, work: &mut OperationWork<'_>) -> RequestEncoding<'static> {
///     request.encoding(RequestPolicy::default(), work).unwrap()
/// }
/// ```
pub struct RequestEncoding<'a> {
    request: &'a OwnedRequest,
    policy: RequestPolicy,
}
struct EncodingChoice {
    length: usize,
    compressed_payload: Option<usize>,
    bitmap: u32,
}
impl RequestEncoding<'_> {
    /// Count the selected physical frame under the current policy and work budget.
    pub fn encoded_len(&self, work: &mut OperationWork<'_>) -> Result<usize> {
        Ok(self.select(work)?.length)
    }
    /// Admit the full immutable payload and all remaining passes before modifying caller storage.
    pub fn encode_into(&self, out: &mut [u8], work: &mut OperationWork<'_>) -> Result<usize> {
        let choice = self.select(work)?;
        if out.len() < choice.length {
            return Err(Kind::OutputTooSmall.into());
        }
        let source = self.request.expose();
        let physical_length = u32::try_from(choice.length).map_err(|_| Kind::Overflow)?;
        let logical_length = u32::try_from(source.len() - FIXED).map_err(|_| Kind::Overflow)?;
        let wrapper_length = choice
            .compressed_payload
            .map(|length| {
                length
                    .checked_add(10)
                    .ok_or(Kind::Overflow)
                    .and_then(|length| u32::try_from(length).map_err(|_| Kind::Overflow))
            })
            .transpose()?;
        let emit_work = if let Some(length) = choice.compressed_payload {
            rle::encoding_emit_work(source.len() - FIXED, length)?
                .checked_add(58)
                .ok_or(Kind::Overflow)?
        } else {
            source.len().checked_add(8).ok_or(Kind::Overflow)?
        };
        charge(work, emit_work)?;
        if choice.compressed_payload.is_some() {
            out[..FIXED].copy_from_slice(&source[..FIXED]);
            out[40..44].copy_from_slice(
                &wrapper_length
                    .expect("compressed wrapper length")
                    .to_be_bytes(),
            );
            out[44..46].copy_from_slice(&0x3832u16.to_be_bytes());
            out[46..50].copy_from_slice(&logical_length.to_be_bytes());
            rle::emit_encoded(&source[FIXED..], &mut out[50..choice.length]);
        } else {
            out[..choice.length].copy_from_slice(source);
        }
        out[..4].copy_from_slice(&physical_length.to_be_bytes());
        out[20..24].copy_from_slice(&choice.bitmap.to_be_bytes());
        Ok(choice.length)
    }
    /// Retain the final physical request in the canonical owner's ledger while both owners are alive.
    pub fn encode_owned(&self, work: &mut OperationWork<'_>) -> Result<OwnedRequest> {
        let choice = self.select(work)?;
        OwnedRequest::allocate(
            choice.length,
            choice.compressed_payload.is_some(),
            &self.request.ledger,
            work,
            |out, work| self.encode_into(out, work).map(|_| ()),
        )
    }
    /// Separate candidate coding from Source's adoption thresholds; policy alone seals both known bits.
    fn select(&self, work: &mut OperationWork<'_>) -> Result<EncodingChoice> {
        self.request.check_canonical(work)?;
        charge(work, FIXED)?;
        let source = self.request.expose();
        let mut bitmap =
            u32::from_be_bytes(source[20..24].try_into().expect("canonical SQL template"));
        bitmap &= !(0x0008_0000 | 0x0004_0000);
        if self.policy.reply == ReplyCompression::Rle {
            bitmap |= 0x0004_0000;
        }
        let mut compressed_payload = None;
        if self.policy.request == RequestCompression::Rle && source.len() > 1064 {
            let original = source.len() - FIXED;
            let candidate = rle::candidate_len(&source[FIXED..], work)?;
            if candidate > 0 && candidate < original {
                let savings = original - candidate;
                let percentage = u64::try_from(savings)
                    .map_err(|_| Kind::Overflow)?
                    .checked_mul(100)
                    .ok_or(Kind::Overflow)?
                    / u64::try_from(original).map_err(|_| Kind::Overflow)?;
                if savings >= 512 && percentage >= 10 {
                    compressed_payload = Some(candidate);
                }
            }
        }
        let length = if let Some(candidate) = compressed_payload {
            bitmap |= 0x0008_0000;
            candidate.checked_add(50).ok_or(Kind::Overflow)?
        } else {
            source.len()
        };
        work.limits().check(Resource::FrameBytes, length)?;
        u32::try_from(length).map_err(|_| Kind::Overflow)?;
        Ok(EncodingChoice {
            length,
            compressed_payload,
            bitmap,
        })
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
    storage: Arc<ReplyStorage>,
    lease: RetentionLease,
}
/// Immutable validation result: body views and the CP index live until the final envelope drops.
struct ReplyStorage {
    raw: RawRegion,
    expanded: Option<RawRegion>,
    parameters: Vec<ParameterIndex>,
    header: Header,
    lease: RetentionLease,
}
/// Fixed accounting model for the shared validation control block, excluding allocator internals.
const REPLY_ARC_CONTROL_BYTES: usize = 32;
impl ReplyEnvelope {
    /// Require one exact frame and all valid LL/CPs before returning any parameter to a consumer.
    /// Physical receive admission/frame counting is the caller's earlier responsibility; parsing never calls frame().
    /// Compressed input requires the explicit negotiated mode; the default never guesses RLE.
    pub fn parse(raw: &RawRegion, work: &mut OperationWork<'_>) -> Result<Self> {
        Self::parse_with_compression(raw, ReplyCompression::None, work)
    }
    /// Preserve physical bytes while validating a single explicitly negotiated RLE wrapper and its expansion.
    pub fn parse_with_compression(
        raw: &RawRegion,
        mode: ReplyCompression,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        work.limits().check(
            physical_resource(raw.backing_kind()),
            raw.backing_capacity(),
        )?;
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
        if flags & 1 != 0 {
            return Err(Kind::UnsupportedCompression.into());
        }
        let expanded = if compression & 0x8000_0000 != 0 {
            if mode != ReplyCompression::Rle {
                return Err(Kind::UnsupportedCompression.into());
            }
            let mut parameters = frame.parameters().map_err(wire_error)?;
            if parameters.len() != 1 {
                return Err(Kind::InvalidFrame.into());
            }
            let wrapper = parameters.next().expect("one RLE wrapper");
            if wrapper.code_point() != 0x3832 {
                return Err(Kind::InvalidFrame.into());
            }
            let payload = wrapper.expose_data();
            let declaration = payload.get(..4).ok_or(Kind::InvalidLength)?;
            let declared = usize::try_from(u32::from_be_bytes(
                declaration.try_into().expect("RLE declaration"),
            ))
            .map_err(|_| Kind::Overflow)?;
            if declared == 0 {
                return Err(Kind::InvalidLength.into());
            }
            let expanded_length = FIXED.checked_add(declared).ok_or(Kind::Overflow)?;
            work.limits()
                .check(Resource::ExpandedBytes, expanded_length)?;
            let encoded = &payload[4..];
            let actual = rle::expanded_len(encoded, work)?;
            if actual != declared {
                return Err(Kind::InvalidLength.into());
            }
            let total = u32::try_from(expanded_length).map_err(|_| Kind::Overflow)?;
            Some(RawRegion::allocate_with(
                RawBackingKind::Expanded,
                expanded_length,
                raw.ledger(),
                work,
                |destination, work| {
                    let emit = rle::decoding_emit_work(encoded.len(), declared)?
                        .checked_add(FIXED + 4)
                        .ok_or(Kind::Overflow)?;
                    charge(work, emit)?;
                    destination[..FIXED].copy_from_slice(&raw.expose()[..FIXED]);
                    destination[..4].copy_from_slice(&total.to_be_bytes());
                    // The copied SQL flags remain untouched. Only logical CP parsing follows;
                    // reentering compression dispatch would mistake them for a nested wrapper.
                    rle::emit_decoded(encoded, &mut destination[FIXED..]);
                    Ok(())
                },
            )?)
        } else {
            None
        };
        Self::index_parameters(raw, expanded, header, work)
    }
    /// CP indexes address the logical backing; physical header and raw storage remain separate.
    fn index_parameters(
        raw: &RawRegion,
        expanded: Option<RawRegion>,
        header: Header,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        let logical = expanded.as_ref().unwrap_or(raw);
        let limits = wire_limits(work.limits(), logical.backing_kind())?;
        charge(work, logical.len())?;
        let frame = FrameView::parse_exact(logical.expose(), limits).map_err(wire_error)?;
        let parameters = frame.parameters().map_err(wire_error)?;
        let count = parameters.len();
        work.limits().check(Resource::LogicalCodepoints, count)?;
        let requested_index = count
            .checked_mul(size_of::<ParameterIndex>())
            .ok_or(Kind::Overflow)?;
        let requested = size_of::<ReplyStorage>()
            .checked_add(REPLY_ARC_CONTROL_BYTES)
            .and_then(|bytes| bytes.checked_add(requested_index))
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
        charge(work, logical.len())?;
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
        let handle_lease = raw.ledger().lease(size_of::<Self>(), 1)?;
        charge(work, size_of::<Self>())?;
        let storage = Arc::new(ReplyStorage {
            raw,
            expanded,
            parameters: index,
            header,
            lease,
        });
        Ok(Self {
            storage,
            lease: handle_lease,
        })
    }
    /// Inspect the validated common header without assigning SQL operation/result semantics.
    pub fn header(&self) -> Header {
        self.storage.header
    }
    /// Explicitly borrow the complete original frame, including unknown template bits and CP tails.
    pub fn raw(&self) -> &RawRegion {
        &self.storage.raw
    }
    /// Borrow the validated logical header/CP stream, whose SQL flag bits still match physical input.
    pub fn logical_raw(&self) -> &RawRegion {
        self.storage.expanded.as_ref().unwrap_or(&self.storage.raw)
    }
    /// Recheck both simultaneously retained backings when a consumer uses another operation policy.
    pub(crate) fn check_current_limits(&self, work: &OperationWork<'_>) -> Result<()> {
        work.limits().check(
            physical_resource(self.storage.raw.backing_kind()),
            self.storage.raw.backing_capacity(),
        )?;
        if let Some(expanded) = &self.storage.expanded {
            work.limits()
                .check(Resource::ExpandedBytes, expanded.backing_capacity())?;
        }
        work.limits().check(
            Resource::LogicalCodepoints,
            self.storage.parameters.capacity(),
        )?;
        Ok(())
    }
    /// Borrow only the admitted native index extent; no parameter extraction or clone is provided.
    pub(crate) fn index_capacity(&self) -> usize {
        self.storage.parameters.capacity()
    }
    /// Explicitly borrow all twenty SQL-template bytes; no unknown field is discarded.
    pub fn template(&self) -> &[u8] {
        &self.storage.raw.expose()[20..FIXED]
    }
    /// Inspect the unmodified physical SQL flag word; unsupported VLF was rejected.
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
        self.storage.parameters.len()
    }
    /// Borrow one entry by wire index; no code-point-keyed last-wins map is provided.
    pub fn parameter(&self, index: usize) -> Option<CodePointRef<'_>> {
        self.storage
            .parameters
            .get(index)
            .map(|entry| CodePointRef {
                code_point: entry.code_point,
                bytes: &self.logical_raw().expose()[entry.range.clone()],
            })
    }
    /// Borrow all entries in wire order without copying payload bytes.
    pub fn parameters(&self) -> impl ExactSizeIterator<Item = CodePointRef<'_>> + '_ {
        self.storage.parameters.iter().map(|entry| CodePointRef {
            code_point: entry.code_point,
            bytes: &self.logical_raw().expose()[entry.range.clone()],
        })
    }
    /// Retain a protocol record after this envelope drops. It remains bounded by its backing kind,
    /// not scalar ValueBytes; every new record owner pays a same-ledger view/header charge.
    pub fn retain_parameter(
        &self,
        index: usize,
        work: &mut OperationWork<'_>,
    ) -> Result<Option<RawRegion>> {
        self.storage
            .parameters
            .get(index)
            .map(|entry| {
                self.logical_raw()
                    .record_slice(entry.range.start, entry.range.len(), work)
            })
            .transpose()
    }
    /// Inspect shared validation/index/control retention, excluding body views and this handle.
    /// Every share reports the same charge; the ledger pays it once until the final owner drops.
    pub fn index_charge(&self) -> u64 {
        self.storage.lease.charged_bytes()
    }
    /// Inspect this independently admitted handle's charge, separate from shared validation storage.
    pub fn handle_charge(&self) -> u64 {
        self.lease.charged_bytes()
    }
    /// Retain one already validated reply without copying its bodies/index or expanding RLE again.
    /// Current physical/expanded/index caps apply before the original ledger admits another handle.
    pub fn try_share(&self, work: &mut OperationWork<'_>) -> Result<Self> {
        self.check_current_limits(work)?;
        charge(work, size_of::<Self>())?;
        let lease = self.storage.raw.ledger().lease(size_of::<Self>(), 1)?;
        Ok(Self {
            storage: Arc::clone(&self.storage),
            lease,
        })
    }
}

/// Keep SQL cap conversion local while reusing the common parser's exact frame/LLCP validation.
fn wire_limits(limits: &DatabaseLimits, kind: RawBackingKind) -> Result<WireLimits> {
    let resource = physical_resource(kind);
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
/// Backing policy is independent from scalar value width and from negotiated compression.
fn physical_resource(kind: RawBackingKind) -> Resource {
    match kind {
        RawBackingKind::Frame => Resource::FrameBytes,
        RawBackingKind::Expanded => Resource::ExpandedBytes,
        RawBackingKind::Row => Resource::RowBytes,
    }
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
    RequestEncoding<'_>,
    ReplyEnvelope,
    CodePointRef<'_>
);

#[cfg(test)]
mod rle_tests {
    use super::*;
    use crate::database::limits::{DatabaseLimits, ENTRY_BYTES, WorkBudget};
    #[test]
    fn sharing_rechecks_spare_expanded_and_index_capacity_before_charging() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits.clone());
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let mut bytes = vec![0u8; 56];
        bytes[..4].copy_from_slice(&56u32.to_be_bytes());
        bytes[6..8].copy_from_slice(&[0xe0, 4]);
        bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
        bytes[24] = 0x80;
        bytes[40..50].copy_from_slice(&[0, 0, 0, 16, 0x38, 0x32, 0, 0, 0, 6]);
        bytes[50..].copy_from_slice(&[0, 0, 0, 6, 0x7f, 0xfe]);
        let raw = RawRegion::from_owned(RawBackingKind::Frame, bytes, &ledger, &mut work).unwrap();
        let mut envelope =
            ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, &mut work).unwrap();
        let storage = Arc::get_mut(&mut envelope.storage).unwrap();
        let logical_length = storage.expanded.as_ref().unwrap().len();
        // Trusted fixture construction retains valid bytes/ranges while independently enlarging
        // and paying both capacities; a length-only check cannot reject either policy below.
        let mut expanded = Vec::with_capacity(logical_length + 128);
        expanded.extend_from_slice(storage.expanded.as_ref().unwrap().expose());
        storage.expanded = Some(
            RawRegion::from_owned(RawBackingKind::Expanded, expanded, &ledger, &mut work).unwrap(),
        );
        assert!(storage.expanded.as_ref().unwrap().backing_capacity() > logical_length);
        let count = storage.parameters.len();
        let old_capacity = storage.parameters.capacity();
        storage.parameters.reserve_exact(8);
        let extra = (storage.parameters.capacity() - old_capacity)
            .checked_mul(size_of::<ParameterIndex>())
            .unwrap();
        storage.lease.grow(extra).unwrap();
        charge(&mut work, extra).unwrap();
        assert!(storage.parameters.capacity() > count);
        let before = ledger.used().unwrap();
        for resource in [Resource::ExpandedBytes, Resource::LogicalCodepoints] {
            let mut settings = limits.settings();
            if resource == Resource::ExpandedBytes {
                for dependent in [
                    Resource::ExpandedBytes,
                    Resource::RowBytes,
                    Resource::ValueBytes,
                    Resource::ChunkBytes,
                ] {
                    settings.set(dependent, logical_length as u64);
                }
            } else {
                settings.set(Resource::LogicalCodepoints, count as u64);
            }
            let mut current = WorkBudget::new(DatabaseLimits::new(settings).unwrap());
            let mut current_execution = current.execution();
            let mut current_work = current_execution.operation(&mut current).unwrap();
            assert_eq!(
                envelope.try_share(&mut current_work).unwrap_err().kind(),
                Kind::Limit
            );
            assert_eq!(current_work.used(), (1, 0));
            assert_eq!(ledger.used().unwrap(), before);
        }
        let share = envelope.try_share(&mut work).unwrap();
        assert_eq!(share.parameter_count(), count);
        drop(share);
        drop(envelope);
        drop(raw);
        assert_eq!(
            ledger.used().unwrap(),
            (crate::database::limits::LEDGER_BYTES, 0)
        );
    }
    #[test]
    fn expanded_envelope_inline_and_actual_index_capacity_are_independently_paid() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let mut bytes = vec![0u8; 56];
        bytes[..4].copy_from_slice(&56u32.to_be_bytes());
        bytes[6..8].copy_from_slice(&[0xe0, 4]);
        bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
        bytes[24] = 0x80;
        bytes[40..50].copy_from_slice(&[0, 0, 0, 16, 0x38, 0x32, 0, 0, 0, 6]);
        bytes[50..].copy_from_slice(&[0, 0, 0, 6, 0x7f, 0xfe]);
        let raw = RawRegion::from_owned(RawBackingKind::Frame, bytes, &ledger, &mut work).unwrap();
        let before = ledger.used().unwrap();
        let envelope =
            ReplyEnvelope::parse_with_compression(&raw, ReplyCompression::Rle, &mut work).unwrap();
        let expected = (size_of::<ReplyStorage>()
            + REPLY_ARC_CONTROL_BYTES
            + envelope.storage.parameters.capacity() * size_of::<ParameterIndex>())
            as u64
            + ENTRY_BYTES;
        assert_eq!(envelope.index_charge(), expected);
        let expanded = envelope.logical_raw().charges();
        assert_eq!(
            ledger.used().unwrap(),
            (
                before.0
                    + expanded.0
                    + expanded.1
                    + envelope.raw().charges().1
                    + expected
                    + envelope.handle_charge(),
                before.1 + 5
            )
        );
        assert_eq!(envelope.parameter_count(), 1);
        assert_eq!(envelope.parameter(0).unwrap().code_point(), 0x7ffe);
        let share = envelope.try_share(&mut work).unwrap();
        assert!(Arc::ptr_eq(&envelope.storage, &share.storage));
        assert_eq!(
            envelope.storage.parameters.as_ptr(),
            share.storage.parameters.as_ptr()
        );
        let retained = ledger.used().unwrap();
        assert_eq!(
            retained.0,
            before.0
                + expanded.0
                + expanded.1
                + envelope.raw().charges().1
                + expected
                + 2 * envelope.handle_charge()
        );
        drop(envelope);
        assert_eq!(share.parameter(0).unwrap().code_point(), 0x7ffe);
        assert!(ledger.used().unwrap().0 > before.0);
        drop(share);
        assert_eq!(ledger.used().unwrap(), before);
    }
}
