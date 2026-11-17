//! Prepared command-server requests keep framing separate from transport and semantic values.
//! ACS RCExchangeAttributesRequestDataStream, RCRunCommandRequestDataStream and RCCallProgramRequestDataStream
//! facts: 20261116-native-hostserver-program F1/F3/F5/F6/N1/N2, architecture C3 / one communication request.
use super::{
    HostCapabilities, Parameter,
    error::{ErrorKind, Result},
    limits::{Budget, ProgramLimits, Resource},
    names::{Library, ProgramName},
    rle,
    values::text_error,
};
use crate::secret::SecretBytes;
use std::fmt;
use ts5250_ebcdic::strict::StrictCodec;
use zeroize::Zeroizing;

/// The requested message policy is transformed only by an explicit host DS level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageOption {
    All,
    None,
    Last,
}
impl MessageOption {
    /// Preserve the distinct DS7, DS10 and DS11 option transitions.
    pub const fn wire_value(self, ds: u16) -> u8 {
        match self {
            Self::None => 1,
            Self::All => {
                if ds >= 11 {
                    5
                } else if ds >= 10 {
                    3
                } else {
                    0
                }
            }
            Self::Last => {
                if ds >= 11 {
                    6
                } else if ds >= 10 {
                    4
                } else if ds >= 7 {
                    2
                } else {
                    0
                }
            }
        }
    }
}
/// An NLV is exactly four decimal ASCII digits, not a general identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nlv([u8; 4]);
impl Nlv {
    /// Validate all locale digits before any request allocation.
    pub fn new(digits: [u8; 4]) -> Result<Self> {
        if !digits.iter().all(u8::is_ascii_digit) {
            return Err(ErrorKind::InvalidValue.into());
        }
        Ok(Self(digits))
    }
    /// Explicitly borrow the validated locale notation.
    pub fn expose(&self) -> &[u8; 4] {
        &self.0
    }
}
impl Default for Nlv {
    fn default() -> Self {
        Self(*b"2924")
    }
}
/// A reply's family controls interpretation of counts and records later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyKind {
    Attributes,
    Command,
    Program,
}
/// Output mapping preserves requested capacity independently of the encoded max(input,output).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputArgument {
    pub index: usize,
    pub requested_capacity: usize,
}
/// Only non-content metadata survives alongside the prepared frame.
#[derive(Debug)]
pub struct ReplyPlan {
    kind: ReplyKind,
    parameter_count: usize,
    outputs: Vec<OutputArgument>,
}
impl ReplyPlan {
    /// Inspect the expected reply family.
    pub const fn kind(&self) -> ReplyKind {
        self.kind
    }
    /// Inspect the original argument count, including input-only and null arguments.
    pub const fn parameter_count(&self) -> usize {
        self.parameter_count
    }
    /// Borrow the preallocated output-to-request mapping.
    pub fn outputs(&self) -> &[OutputArgument] {
        &self.outputs
    }
}
/// A complete erased allocation with only its four correlation bytes left unbound.
pub struct BindableRequest {
    bytes: Zeroizing<Vec<u8>>,
}
impl BindableRequest {
    /// Inspect size without exposing the frame contents.
    pub fn frame_len(&self) -> usize {
        self.bytes.len()
    }
    /// Patch a validated allocation and transfer it without allocation, semantic checks or payload copies.
    pub fn bind(mut self, correlation: u32) -> SecretBytes {
        self.bytes[12..16].copy_from_slice(&correlation.to_be_bytes());
        SecretBytes::new(std::mem::take(&mut *self.bytes))
    }
}
/// A preflighted frame and reply metadata can be separated before a transport lease is acquired.
pub struct PreparedRequest {
    frame: BindableRequest,
    reply: ReplyPlan,
}
impl PreparedRequest {
    /// Inspect the complete encoded frame size before transport admission.
    pub fn frame_len(&self) -> usize {
        self.frame.frame_len()
    }
    /// Borrow reply metadata before deciding to send.
    pub fn reply_plan(&self) -> &ReplyPlan {
        &self.reply
    }
    /// Move metadata outside the lease factory; both moves are allocation-free.
    pub fn into_parts(self) -> (ReplyPlan, BindableRequest) {
        (self.reply, self.frame)
    }
}
macro_rules! redacted {($($name:ty),*)=>{$(impl fmt::Debug for $name {fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {f.write_str(concat!(stringify!($name)," { redacted }"))}} impl fmt::Display for $name {fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {f.write_str(concat!(stringify!($name)," { redacted }"))}})*};}
redacted!(PreparedRequest, BindableRequest);

/// Build the fixed command-server attribute request with explicit locale and no credentials.
pub fn prepare_attributes(nlv: Nlv, budget: &mut Budget) -> Result<PreparedRequest> {
    admit_frame(34, 0, budget)?;
    let mut bytes = frame(34, 14, 0x1001)?;
    bytes[20..24].copy_from_slice(&13488u32.to_be_bytes());
    for (out, digit) in bytes[24..28].iter_mut().zip(nlv.0) {
        *out = 0xF0 | (digit - b'0');
    }
    bytes[28..32].copy_from_slice(&1u32.to_be_bytes());
    Ok(prepared(bytes, ReplyKind::Attributes, 0, Vec::new()))
}
/// Own command text only until its fully validated exact frame has been emitted.
pub fn prepare_command(
    command: String,
    capabilities: HostCapabilities,
    option: MessageOption,
    budget: &mut Budget,
) -> Result<PreparedRequest> {
    let command = Zeroizing::new(command);
    let units = command.encode_utf16().count();
    budget.limits().check(Resource::CommandUnits, units)?;
    let unicode = capabilities.data_stream_level >= 10;
    let ccsid = if unicode {
        1200
    } else {
        capabilities.job_ccsid
    };
    let codec = StrictCodec::new(ccsid).map_err(text_error)?;
    let body = codec.encoded_len(&command).map_err(text_error)?;
    budget.limits().check(Resource::ArgumentBytes, body)?;
    let overhead = if unicode { 31usize } else { 27 };
    let total = overhead.checked_add(body).ok_or(ErrorKind::Overflow)?;
    admit_frame(total, 0, budget)?;
    let mut bytes = frame(total, 1, 0x1002)?;
    bytes[20] = option.wire_value(capabilities.data_stream_level);
    let ll = total - 21;
    bytes[21..25].copy_from_slice(&(ll as u32).to_be_bytes());
    bytes[25..27].copy_from_slice(&(if unicode { 0x1104u16 } else { 0x1101 }).to_be_bytes());
    if unicode {
        bytes[27..31].copy_from_slice(&1200u32.to_be_bytes());
    }
    codec
        .encode_into(&command, &mut bytes[overhead..])
        .map_err(text_error)?;
    Ok(prepared(bytes, ReplyKind::Command, 0, Vec::new()))
}
/// Validate every argument and name before allocating the final frame; consumed inputs are not retained.
pub fn prepare_program(
    name: ProgramName,
    parameters: Vec<Parameter>,
    capabilities: HostCapabilities,
    option: MessageOption,
    budget: &mut Budget,
) -> Result<PreparedRequest> {
    capabilities.validate_parameters(&parameters, None, budget.limits())?;
    let codec = StrictCodec::new(capabilities.job_ccsid).map_err(text_error)?;
    let object = encoded_name(codec, name.object().name().expose())?;
    let library = encoded_name(
        codec,
        match name.object().library() {
            Library::Name(v) => v.expose(),
            Library::LibraryList => "*LIBL",
            Library::Current => "*CURLIB",
        },
    )?;
    let mut total = 43usize;
    let mut output_count = 0usize;
    for p in &parameters {
        let plan = record_plan(p, capabilities.data_stream_level, budget.limits())?;
        total = total
            .checked_add(12)
            .and_then(|v| v.checked_add(plan.body))
            .ok_or(ErrorKind::Overflow)?;
        if p.dimensions()?.1 > 0 {
            output_count = output_count.checked_add(1).ok_or(ErrorKind::Overflow)?;
        }
    }
    let metadata_bytes = output_count
        .checked_mul(std::mem::size_of::<OutputArgument>())
        .ok_or(ErrorKind::Overflow)?;
    let argument_total = budget
        .used(Resource::Arguments)
        .checked_add(parameters.len())
        .ok_or(ErrorKind::Overflow)?;
    budget.limits().check(Resource::Arguments, argument_total)?;
    admit_frame(total, metadata_bytes, budget)?;
    budget.charge(Resource::Arguments, parameters.len())?;
    let mut outputs = Vec::new();
    outputs
        .try_reserve_exact(output_count)
        .map_err(|_| ErrorKind::AllocationFailed)?;
    for (index, p) in parameters.iter().enumerate() {
        let requested_capacity = p.dimensions()?.1;
        if requested_capacity > 0 {
            outputs.push(OutputArgument {
                index,
                requested_capacity,
            });
        }
    }
    let mut bytes = frame(total, 23, 0x1003)?;
    bytes[20..30].copy_from_slice(&*object);
    bytes[30..40].copy_from_slice(&*library);
    bytes[40] = option.wire_value(capabilities.data_stream_level);
    bytes[41..43].copy_from_slice(&(parameters.len() as u16).to_be_bytes());
    let mut at = 43;
    for p in &parameters {
        let plan = record_plan(p, capabilities.data_stream_level, budget.limits())?;
        let end = at + 12 + plan.body;
        bytes[at..at + 4].copy_from_slice(&((12 + plan.body) as u32).to_be_bytes());
        bytes[at + 4..at + 6].copy_from_slice(&0x1103u16.to_be_bytes());
        bytes[at + 6..at + 10].copy_from_slice(&(plan.maximum as u32).to_be_bytes());
        bytes[at + 10..at + 12].copy_from_slice(&plan.usage.to_be_bytes());
        let input = parameter_input(p);
        if plan.compressed {
            rle::compress_into(
                input,
                plan.maximum,
                &mut bytes[at + 12..end],
                budget.limits(),
            )?;
        } else {
            bytes[at + 12..end].copy_from_slice(&input[..plan.body]);
        }
        at = end;
    }
    Ok(prepared(
        bytes,
        ReplyKind::Program,
        parameters.len(),
        outputs,
    ))
}
/// Keep only record dimensions on the stack; the caller's original input remains the sole plaintext prefix.
struct RecordPlan {
    maximum: usize,
    body: usize,
    usage: u16,
    compressed: bool,
}
/// Share size/usage selection between preflight and deterministic emit, including the strict 1024 threshold.
fn record_plan(parameter: &Parameter, ds: u16, limits: &ProgramLimits) -> Result<RecordPlan> {
    let (input_len, output) = parameter.dimensions()?;
    if matches!(parameter, Parameter::Null) {
        return Ok(RecordPlan {
            maximum: 0,
            body: 0,
            usage: 255,
            compressed: false,
        });
    }
    let maximum = input_len.max(output);
    if matches!(parameter, Parameter::Output { .. }) {
        return Ok(RecordPlan {
            maximum,
            body: 0,
            usage: 22,
            compressed: false,
        });
    }
    let input = parameter_input(parameter);
    if maximum > 1024
        && let Some(body) = rle::compressed_len(input, maximum, limits)?
    {
        return Ok(RecordPlan {
            maximum,
            body,
            usage: if output > 0 { 23 } else { 21 },
            compressed: true,
        });
    }
    let body = input.iter().rposition(|&v| v != 0).map_or(0, |i| i + 1);
    Ok(RecordPlan {
        maximum,
        body,
        usage: if output == 0 {
            11
        } else if ds < 5 {
            13
        } else {
            33
        },
        compressed: false,
    })
}
/// Reuse the request owner's compression/trim decision during higher-level ABI preflight.
pub(super) fn parameter_record_length(
    parameter: &Parameter,
    ds: u16,
    limits: &ProgramLimits,
) -> Result<usize> {
    12usize
        .checked_add(record_plan(parameter, ds, limits)?.body)
        .ok_or_else(|| ErrorKind::Overflow.into())
}
/// Borrow only an explicitly input-bearing parameter; output and null contribute no data bytes.
fn parameter_input(parameter: &Parameter) -> &[u8] {
    match parameter {
        Parameter::Input(v) | Parameter::InputOutput { input: v, .. } => v.expose(),
        _ => &[],
    }
}
/// Encode ten complete bytes without truncation or implicit Unicode normalization.
pub(super) fn encoded_name(codec: StrictCodec, text: &str) -> Result<Zeroizing<[u8; 10]>> {
    let length = codec.encoded_len(text).map_err(text_error)?;
    let remaining = 10usize.checked_sub(length).ok_or(ErrorKind::InvalidName)?;
    let mut space = Zeroizing::new([0u8; 8]);
    let pad = codec.encode_into(" ", &mut *space).map_err(text_error)?;
    if !remaining.is_multiple_of(pad) {
        return Err(ErrorKind::InvalidName.into());
    }
    let mut bytes = Zeroizing::new([0u8; 10]);
    codec.encode_into(text, &mut *bytes).map_err(text_error)?;
    for (i, b) in bytes[length..].iter_mut().enumerate() {
        *b = space[i % pad];
    }
    Ok(bytes)
}
/// Admit final storage and metadata together, before either reserve or emit can happen.
fn admit_frame(total: usize, metadata: usize, budget: &mut Budget) -> Result<()> {
    budget.limits().check(Resource::FrameBytes, total)?;
    u32::try_from(total).map_err(|_| ErrorKind::Overflow)?;
    let cost = total.checked_add(metadata).ok_or(ErrorKind::Overflow)?;
    budget.charge(Resource::TotalBytes, cost)
}
/// Allocate the final frame directly; no full template/body temporary is created.
fn frame(total: usize, template: u16, id: u16) -> Result<Zeroizing<Vec<u8>>> {
    let mut bytes = Zeroizing::new(Vec::new());
    bytes
        .try_reserve_exact(total)
        .map_err(|_| ErrorKind::AllocationFailed)?;
    bytes.resize(total, 0);
    bytes[..4].copy_from_slice(&(total as u32).to_be_bytes());
    bytes[6..8].copy_from_slice(&0xE008u16.to_be_bytes());
    bytes[16..18].copy_from_slice(&template.to_be_bytes());
    bytes[18..20].copy_from_slice(&id.to_be_bytes());
    Ok(bytes)
}
/// Join already complete owned pieces without retaining names, parameters or text.
fn prepared(
    bytes: Zeroizing<Vec<u8>>,
    kind: ReplyKind,
    parameter_count: usize,
    outputs: Vec<OutputArgument>,
) -> PreparedRequest {
    PreparedRequest {
        frame: BindableRequest { bytes },
        reply: ReplyPlan {
            kind,
            parameter_count,
            outputs,
        },
    }
}

// Reply envelopes borrow content from one raw owner. Expanded RLE is the only eager content copy.
use super::{
    messages,
    values::{Value, ValueType},
};
use crate::{limits::WireLimits, wire::Header};
use std::ops::Range;
/// Unknown CP/usage/tail is retained but never reported as a completely interpreted value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpretation {
    Supported,
    Unsupported,
}
/// Attribute warnings are accepted Source outcomes, distinct from fatal negotiation refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttributeStatus {
    Accepted,
    Warning,
    Fatal,
    Unsupported,
}
/// Classify only return codes whose negotiation meaning was established by the Source owner.
fn attribute_status(code: u16) -> AttributeStatus {
    match code {
        0 => AttributeStatus::Accepted,
        256 | 260 | 261 | 262 | 263 | 264 => AttributeStatus::Warning,
        257..=259 => AttributeStatus::Fatal,
        _ => AttributeStatus::Unsupported,
    }
}
/// Command-server attributes preserve unknown prefix bytes and tails in their raw owner.
pub struct AttributesReply {
    raw: SecretBytes,
    header: Header,
    return_code: u16,
    ccsid: Option<u32>,
    ds: Option<u16>,
    conversion_supported: bool,
}
impl AttributesReply {
    /// Inspect fixed header metadata without formatting the body.
    pub const fn header(&self) -> Header {
        self.header
    }
    /// Retain the exact host return code, including accepted warnings.
    pub const fn return_code(&self) -> u16 {
        self.return_code
    }
    /// Inspect accepted warnings separately from known fatal or unknown codes.
    pub fn status(&self) -> AttributeStatus {
        attribute_status(self.return_code)
    }
    /// Keep accepted raw encoding metadata; converter support is a separate check.
    pub const fn job_ccsid(&self) -> Option<u32> {
        self.ccsid
    }
    /// Keep absent or rejected capability metadata absent.
    pub const fn data_stream_level(&self) -> Option<u16> {
        self.ds
    }
    /// Report converter admission separately from opaque host CCSID metadata.
    pub const fn conversion_supported(&self) -> bool {
        self.conversion_supported
    }
    /// Combine separately authenticated version with validated command attributes explicitly.
    pub fn capabilities(&self, version: u32) -> Option<HostCapabilities> {
        if !self.conversion_supported {
            return None;
        }
        Some(HostCapabilities {
            version,
            data_stream_level: self.ds?,
            job_ccsid: self.ccsid?,
        })
    }
    /// Borrow the original bytes without normalizing unknown attributes.
    pub fn expose_raw(&self) -> &[u8] {
        self.raw.expose()
    }
    /// Borrow the eight prefix bytes whose meaning has not been established.
    pub fn expose_unknown_prefix(&self) -> &[u8] {
        &self.raw.expose()[26..34]
    }
    /// Borrow additional response content without guessing its structure.
    pub fn expose_tail(&self) -> &[u8] {
        &self.raw.expose()[36..]
    }
}
/// Decode one exact attribute reply. Use a fresh reply budget: it charges transferred raw once, not request storage.
pub fn decode_attributes(
    raw: SecretBytes,
    correlation: u32,
    budget: &mut Budget,
) -> Result<AttributesReply> {
    let header = reply_header(raw.expose(), correlation, budget.limits())?;
    if header.request_id() != 0x8001 {
        return Err(ErrorKind::UnexpectedReply.into());
    }
    if header.template_length() < 16 || raw.len() < 36 {
        return Err(ErrorKind::InvalidFrame.into());
    }
    let return_code = be16(raw.expose(), 20)?;
    let (ccsid, ds) = if matches!(
        attribute_status(return_code),
        AttributeStatus::Accepted | AttributeStatus::Warning
    ) {
        let ccsid = be32(raw.expose(), 22)?;
        (Some(ccsid), Some(be16(raw.expose(), 34)?))
    } else {
        (None, None)
    };
    // Retained raw storage includes spare capacity, not just the logical frame (child04 D37).
    budget.charge(Resource::TotalBytes, raw.capacity())?;
    let conversion_supported = ccsid.is_some_and(|v| StrictCodec::new(v).is_ok());
    Ok(AttributesReply {
        raw,
        header,
        return_code,
        ccsid,
        ds,
        conversion_supported,
    })
}
struct OutputDescriptor {
    record: Range<usize>,
    body: Range<usize>,
    declared: Option<usize>,
    usage: Option<u16>,
    actual: Option<usize>,
    mapping: OutputArgument,
    expanded: Option<SecretBytes>,
    interpretation: Interpretation,
}
/// Terminal reply retains raw even when a later explicit typed conversion fails.
pub struct CallReply {
    raw: SecretBytes,
    header: Header,
    return_code: u16,
    outputs: Vec<OutputDescriptor>,
    messages: Vec<messages::Descriptor>,
    tail: Range<usize>,
    interpretation: Interpretation,
}
impl CallReply {
    /// Inspect only transport-independent fixed header metadata.
    pub const fn header(&self) -> Header {
        self.header
    }
    /// Return the host RC without converting a rejection to a transport/parse error.
    pub const fn return_code(&self) -> u16 {
        self.return_code
    }
    /// Inspect whether every known envelope was interpreted completely.
    pub const fn interpretation(&self) -> Interpretation {
        self.interpretation
    }
    /// Borrow the complete original terminal frame explicitly.
    pub fn expose_raw(&self) -> &[u8] {
        self.raw.expose()
    }
    /// Borrow bytes following the declared records, rather than silently discarding them.
    pub fn expose_tail(&self) -> &[u8] {
        &self.raw.expose()[self.tail.clone()]
    }
    /// Borrow a validated output by output ordinal; its argument index is separate metadata.
    pub fn output(&self, index: usize) -> Option<Output<'_>> {
        Some(Output {
            raw: self.raw.expose(),
            descriptor: self.outputs.get(index)?,
        })
    }
    /// Inspect the number of actual returned output records.
    pub fn output_count(&self) -> usize {
        self.outputs.len()
    }
    /// Iterate validated diagnostics without copying content.
    pub fn messages(&self) -> messages::Messages<'_> {
        messages::Messages::new(self.raw.expose(), &self.messages)
    }
    /// Convert one output by exact type while keeping this original reply available on every local error.
    pub fn decode_output(
        &self,
        index: usize,
        kind: ValueType,
        budget: &mut Budget,
    ) -> Result<Value> {
        self.output(index)
            .ok_or(ErrorKind::InvalidParameter)?
            .decode(kind, budget)
    }
}
/// One output keeps request capacity, declaration and actual expansion distinct.
pub struct Output<'a> {
    raw: &'a [u8],
    descriptor: &'a OutputDescriptor,
}
impl<'a> Output<'a> {
    /// Identify the original argument rather than treating output ordinal as argument index.
    pub fn argument_index(&self) -> usize {
        self.descriptor.mapping.index
    }
    /// Inspect the caller's original output capacity, not wire max(input,output).
    pub fn requested_capacity(&self) -> usize {
        self.descriptor.mapping.requested_capacity
    }
    /// Unknown CPs do not invent a declaration.
    pub fn declared_len(&self) -> Option<usize> {
        self.descriptor.declared
    }
    /// Unknown CPs do not invent a usage code.
    pub fn usage(&self) -> Option<u16> {
        self.descriptor.usage
    }
    /// Unknown usage has no guessed decoded length.
    pub fn actual_len(&self) -> Option<usize> {
        self.descriptor.actual
    }
    /// Inspect whether this record can be materialized safely.
    pub fn interpretation(&self) -> Interpretation {
        self.descriptor.interpretation
    }
    /// Borrow the original LL/CP record including its wire representation.
    pub fn expose_record(&self) -> &[u8] {
        &self.raw[self.descriptor.record.clone()]
    }
    /// Borrow original body bytes, without confusing RLE bytes with expanded contents.
    pub fn expose_body(&self) -> &[u8] {
        &self.raw[self.descriptor.body.clone()]
    }
    /// Borrow interpreted stored bytes without materializing a logical zero suffix.
    /// RLE returns the existing expanded owner; raw compressed bytes remain expose_body's responsibility.
    pub fn expose_stored_prefix(&self) -> Result<&'a [u8]> {
        if self.descriptor.interpretation != Interpretation::Supported
            || self.descriptor.actual.is_none()
        {
            return Err(ErrorKind::Unsupported.into());
        }
        let descriptor: &'a OutputDescriptor = self.descriptor;
        Ok(match &descriptor.expanded {
            Some(expanded) => expanded.expose(),
            None => &self.raw[descriptor.body.clone()],
        })
    }
    /// Copy an interpreted output only after exact capacity admission; suffix outside the value is unchanged.
    pub fn copy_into(&self, out: &mut [u8]) -> Result<usize> {
        let length = self.descriptor.actual.ok_or(ErrorKind::Unsupported)?;
        self.copy_range_into(0..length, out)
    }
    /// Copy a checked logical subregion, sharing raw/RLE/zero-suffix semantics without allocating a full value.
    pub fn copy_range_into(&self, range: Range<usize>, out: &mut [u8]) -> Result<usize> {
        let actual = self.descriptor.actual.ok_or(ErrorKind::Unsupported)?;
        if range.start > range.end || range.end > actual {
            return Err(ErrorKind::InvalidWidth.into());
        }
        let length = range.end - range.start;
        if out.len() < length {
            return Err(ErrorKind::OutputTooSmall.into());
        }
        let prefix = self.expose_stored_prefix()?;
        let stored_end = range.end.min(prefix.len());
        let stored = stored_end.saturating_sub(range.start);
        if stored > 0 {
            out[..stored].copy_from_slice(&prefix[range.start..stored_end]);
        }
        out[stored..length].fill(0);
        Ok(length)
    }
    /// Explicitly allocate a full value, including logical zero suffix, under a caller-supplied budget.
    pub fn materialize(&self, budget: &mut Budget) -> Result<SecretBytes> {
        let n = self.descriptor.actual.ok_or(ErrorKind::Unsupported)?;
        let mut out = budget.bytes(n)?;
        self.copy_into(&mut out)?;
        Ok(SecretBytes::new(std::mem::take(&mut *out)))
    }
    /// Validate exact dimensions before creating any optional materialization temporary.
    pub fn decode(&self, kind: ValueType, budget: &mut Budget) -> Result<Value> {
        let actual = self.descriptor.actual.ok_or(ErrorKind::Unsupported)?;
        if kind.width()? != actual {
            return Err(ErrorKind::InvalidWidth.into());
        }
        if let Some(expanded) = &self.descriptor.expanded {
            kind.decode(expanded.expose(), budget)
        } else if self.descriptor.body.len() == actual {
            kind.decode(self.expose_body(), budget)
        } else {
            let full = self.materialize(budget)?;
            kind.decode(full.expose(), budget)
        }
    }
}
/// Parse all records and reserve all retained assets before publishing any output or diagnostic.
/// A fresh reply budget accounts for transferred raw plus descriptors and RLE allocation exactly once.
pub fn decode_call(
    raw: SecretBytes,
    correlation: u32,
    plan: &ReplyPlan,
    budget: &mut Budget,
) -> Result<CallReply> {
    let header = reply_header(raw.expose(), correlation, budget.limits())?;
    let id = header.request_id();
    match plan.kind {
        ReplyKind::Command if id == 0x8002 => {}
        ReplyKind::Program if id == 0x8003 || id == 0x9003 => {}
        _ => return Err(ErrorKind::UnexpectedReply.into()),
    }
    if header.template_length() != 4 || raw.len() < 24 {
        return Err(ErrorKind::InvalidFrame.into());
    }
    budget
        .limits()
        .check(Resource::Arguments, plan.parameter_count)?;
    let return_code = be16(raw.expose(), 20)?;
    let count = usize::from(be16(raw.expose(), 22)?);
    let output_mode = plan.kind == ReplyKind::Program && return_code == 0;
    if output_mode && id != 0x8003 {
        return Err(ErrorKind::UnexpectedReply.into());
    }
    if output_mode {
        if count != plan.outputs.len() {
            return Err(ErrorKind::InvalidRecord.into());
        }
    } else {
        budget.limits().check(Resource::Messages, count)?;
    }
    let mut at = 24usize;
    let mut logical = 0usize;
    let mut expanded = 0usize;
    let mut interpretation = Interpretation::Supported;
    // The record count may describe diagnostics; advance output metadata only in the output branch.
    let mut output_mapping = plan.outputs.iter();
    for _ in 0..count {
        let record = record_range(raw.expose(), at)?;
        at = record.end;
        if output_mode {
            let desc = scan_output(
                raw.expose(),
                record,
                *output_mapping.next().ok_or(ErrorKind::InvalidRecord)?,
                budget.limits(),
            )?;
            if desc.interpretation == Interpretation::Unsupported {
                interpretation = Interpretation::Unsupported;
            }
            logical = logical
                .checked_add(desc.actual.unwrap_or(0))
                .ok_or(ErrorKind::Overflow)?;
            if matches!(desc.usage, Some(22 | 23)) {
                expanded = expanded
                    .checked_add(desc.actual.unwrap_or(0))
                    .ok_or(ErrorKind::Overflow)?;
            }
        } else {
            let desc = messages::scan(raw.expose(), record, budget.limits())?;
            if messages::interpretation(&desc) == Interpretation::Unsupported {
                interpretation = Interpretation::Unsupported;
            }
        }
    }
    budget.limits().check(Resource::TotalBytes, logical)?;
    let tail = at..raw.len();
    if !tail.is_empty() {
        interpretation = Interpretation::Unsupported;
    }
    let descriptor_size = if output_mode {
        std::mem::size_of::<OutputDescriptor>()
    } else {
        std::mem::size_of::<messages::Descriptor>()
    };
    let metadata = count
        .checked_mul(descriptor_size)
        .ok_or(ErrorKind::Overflow)?;
    // Raw moves into CallReply, so its entire retained allocation is admitted before metadata/RLE.
    let base = raw
        .capacity()
        .checked_add(metadata)
        .ok_or(ErrorKind::Overflow)?;
    let retained = base.checked_add(expanded).ok_or(ErrorKind::Overflow)?;
    // Pre-admit expansion too, then existing byte allocations consume only their individual shares below.
    let total = budget
        .used(Resource::TotalBytes)
        .checked_add(retained)
        .ok_or(ErrorKind::Overflow)?;
    budget.limits().check(Resource::TotalBytes, total)?;
    budget.charge(Resource::TotalBytes, base)?;
    let mut outputs = Vec::new();
    let mut diagnostics = Vec::new();
    if output_mode {
        outputs
            .try_reserve_exact(count)
            .map_err(|_| ErrorKind::AllocationFailed)?;
    } else {
        diagnostics
            .try_reserve_exact(count)
            .map_err(|_| ErrorKind::AllocationFailed)?;
    }
    let mut at = 24;
    // The record count may describe diagnostics; advance output metadata only in the output branch.
    let mut output_mapping = plan.outputs.iter();
    for _ in 0..count {
        let record = record_range(raw.expose(), at)?;
        at = record.end;
        if output_mode {
            let mut desc = scan_output(
                raw.expose(),
                record,
                *output_mapping.next().ok_or(ErrorKind::InvalidRecord)?,
                budget.limits(),
            )?;
            if matches!(desc.usage, Some(22 | 23)) {
                desc.expanded = Some(rle::decompress_owned(
                    &raw.expose()[desc.body.clone()],
                    budget,
                )?);
            }
            outputs.push(desc);
        } else {
            diagnostics.push(messages::scan(raw.expose(), record, budget.limits())?);
        }
    }
    Ok(CallReply {
        raw,
        header,
        return_code,
        outputs,
        messages: diagnostics,
        tail,
        interpretation,
    })
}
/// Inspect one output without allocating or using declaration/request size as a decompression hint.
fn scan_output(
    raw: &[u8],
    record: Range<usize>,
    mapping: OutputArgument,
    limits: &ProgramLimits,
) -> Result<OutputDescriptor> {
    let cp = be16(raw, record.start + 4)?;
    let mut d = OutputDescriptor {
        record: record.clone(),
        body: record.start + 6..record.end,
        declared: None,
        usage: None,
        actual: None,
        mapping,
        expanded: None,
        interpretation: Interpretation::Unsupported,
    };
    if cp != 0x1103 {
        return Ok(d);
    }
    if record.len() < 12 {
        return Err(ErrorKind::InvalidRecord.into());
    }
    let declared =
        usize::try_from(be32(raw, record.start + 6)?).map_err(|_| ErrorKind::Overflow)?;
    let usage = be16(raw, record.start + 10)?;
    d.declared = Some(declared);
    d.usage = Some(usage);
    d.body = record.start + 12..record.end;
    match usage {
        12 | 13 => {
            if d.body.len() > declared {
                return Err(ErrorKind::InvalidRecord.into());
            }
            limits.check(Resource::ArgumentBytes, declared)?;
            d.actual = Some(declared);
            d.interpretation = Interpretation::Supported;
        }
        22 | 23 => {
            d.actual = Some(rle::decompressed_len(&raw[d.body.clone()], limits)?);
            d.interpretation = Interpretation::Supported;
        }
        _ => {}
    }
    Ok(d)
}
/// Validate inclusive LL without reinterpreting unknown CPs.
fn record_range(raw: &[u8], at: usize) -> Result<Range<usize>> {
    let len = usize::try_from(be32(raw, at)?).map_err(|_| ErrorKind::Overflow)?;
    if len < 6 {
        return Err(ErrorKind::InvalidRecord.into());
    }
    let end = at.checked_add(len).ok_or(ErrorKind::Overflow)?;
    if end > raw.len() {
        return Err(ErrorKind::InvalidRecord.into());
    }
    Ok(at..end)
}
/// Keep header errors fixed and reject mismatched conversations before parsing any body.
fn reply_header(raw: &[u8], correlation: u32, limits: &ProgramLimits) -> Result<Header> {
    limits.check(Resource::FrameBytes, raw.len())?;
    let wire_limits = WireLimits::new(limits.get(Resource::FrameBytes), 4096, 64)
        .map_err(|_| ErrorKind::InvalidFrame)?;
    let header = Header::decode_prefix(raw, wire_limits).map_err(|_| ErrorKind::InvalidFrame)?;
    if header.total_length() as usize != raw.len() {
        return Err(ErrorKind::InvalidFrame.into());
    }
    if header.server_id() != 0xE008 || header.correlation() != correlation {
        return Err(ErrorKind::UnexpectedReply.into());
    }
    Ok(header)
}
/// Read fixed BE fields only after checked slice admission.
fn be16(raw: &[u8], at: usize) -> Result<u16> {
    let end = at.checked_add(2).ok_or(ErrorKind::Overflow)?;
    Ok(u16::from_be_bytes(
        raw.get(at..end)
            .ok_or(ErrorKind::InvalidRecord)?
            .try_into()
            .expect("checked numeric width"),
    ))
}
/// Read fixed BE fields only after checked slice admission.
fn be32(raw: &[u8], at: usize) -> Result<u32> {
    let end = at.checked_add(4).ok_or(ErrorKind::Overflow)?;
    Ok(u32::from_be_bytes(
        raw.get(at..end)
            .ok_or(ErrorKind::InvalidRecord)?
            .try_into()
            .expect("checked numeric width"),
    ))
}
redacted!(AttributesReply, CallReply);
impl fmt::Debug for Output<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Output { redacted }")
    }
}
impl fmt::Display for Output<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Output { redacted }")
    }
}
