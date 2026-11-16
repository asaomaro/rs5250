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
/// Borrow only an explicitly input-bearing parameter; output and null contribute no data bytes.
fn parameter_input(parameter: &Parameter) -> &[u8] {
    match parameter {
        Parameter::Input(v) | Parameter::InputOutput { input: v, .. } => v.expose(),
        _ => &[],
    }
}
/// Encode ten complete bytes without truncation or implicit Unicode normalization.
fn encoded_name(codec: StrictCodec, text: &str) -> Result<Zeroizing<[u8; 10]>> {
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
