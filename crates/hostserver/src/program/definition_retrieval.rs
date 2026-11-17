//! Pure two-request QCDRCMDD planning; no socket, retry, XML parser, or definition cache.
//! ACS Command.refreshXML facts: 20261116-native-hostserver-program F11/L7, child03 D1/D2.
//! The size reply and full reply remain separate owners even when typed interpretation fails.
use super::{
    HostCapabilities, Parameter,
    error::{ErrorKind, ProgramError},
    limits::{Budget, ProgramLimits, Resource},
    names::{CommandName, Library, ObjectName, ProgramName, QualifiedObject},
    values::text_error,
    wire::{self, CallReply, Interpretation, MessageOption, PreparedRequest},
};
use crate::secret::SecretBytes;
use std::{error::Error as StdError, fmt, ops::Range};
use ts5250_ebcdic::strict::StrictCodec;
use zeroize::Zeroizing;

/// Local interpretation failures contain only fixed classifications, never returned XML or identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetrievalError {
    Program(ProgramError),
    InvalidDimensions,
    EmptyDefinition,
    ChangedDefinition,
    InvalidUtf8,
    Unsupported,
}
impl RetrievalError {
    /// Return a stable code without a source message or payload.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Program(error) => error.kind().code(),
            Self::InvalidDimensions => "invalid_dimensions",
            Self::EmptyDefinition => "empty_definition",
            Self::ChangedDefinition => "changed_definition",
            Self::InvalidUtf8 => "invalid_utf8",
            Self::Unsupported => "unsupported",
        }
    }
}
impl From<ProgramError> for RetrievalError {
    fn from(error: ProgramError) -> Self {
        Self::Program(error)
    }
}
impl fmt::Display for RetrievalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
impl StdError for RetrievalError {}
/// A payload-free local result is independent from the retained host RC.
pub type RetrievalResult<T> = std::result::Result<T, RetrievalError>;

/// Preflighted initial request; target ownership is needed only until preparing the second request.
pub struct PreparedSize {
    request: PreparedRequest,
    plan: SizePlan,
}
impl PreparedSize {
    /// Inspect the immutable request before acquiring a conversation guard.
    pub fn frame_len(&self) -> usize {
        self.request.frame_len()
    }
    /// Separate interpretation and the ordinary program frame with no allocation.
    pub fn into_parts(self) -> (SizePlan, PreparedRequest) {
        (self.plan, self.request)
    }
}
/// One consumed initial stage cannot create multiple automatic follow-up requests.
pub struct SizePlan {
    target: CommandName,
    capabilities: HostCapabilities,
    option: MessageOption,
}
/// The initial raw frame survives host refusal, malformed dimensions, limits, and preparation failure.
pub struct SizeReply {
    reply: CallReply,
    next: RetrievalResult<Option<PreparedFull>>,
}
impl SizeReply {
    /// Borrow the first terminal host reply, including diagnostics, explicitly.
    pub fn reply(&self) -> &CallReply {
        &self.reply
    }
    /// Host refusal is None; local typed/preparation failures are Err with the raw reply still retained.
    pub fn next_result(&self) -> RetrievalResult<Option<&PreparedFull>> {
        self.next.as_ref().map(|v| v.as_ref()).map_err(|e| *e)
    }
    /// Transfer the first raw reply and optional next request without cloning either owner.
    pub fn into_parts(self) -> (CallReply, RetrievalResult<Option<PreparedFull>>) {
        (self.reply, self.next)
    }
}
/// Only the explicitly prepared full request can be interpreted by this full-stage plan.
pub struct PreparedFull {
    request: PreparedRequest,
    plan: FullPlan,
}
impl PreparedFull {
    /// Inspect requested receiver capacity separately from XML length.
    pub const fn receiver_capacity(&self) -> usize {
        self.plan.capacity
    }
    /// Inspect the fixed program frame size without exposing its target.
    pub fn frame_len(&self) -> usize {
        self.request.frame_len()
    }
    /// Separate fixed full-stage metadata and the already preflighted ordinary program request.
    pub fn into_parts(self) -> (FullPlan, PreparedRequest) {
        (self.plan, self.request)
    }
}
/// Numeric expected dimensions do not retain a second copy of the command identifier.
pub struct FullPlan {
    capacity: usize,
    first_available: u32,
    limits: ProgramLimits,
}
/// Both terminal frames remain owned; a successful XML view borrows the full reply's existing output storage.
pub struct DefinitionReply {
    size: CallReply,
    full: CallReply,
    region: RetrievalResult<Option<Range<usize>>>,
}
impl DefinitionReply {
    /// Borrow the initial raw terminal reply explicitly.
    pub fn size_reply(&self) -> &CallReply {
        &self.size
    }
    /// Borrow the full raw terminal reply explicitly, including on typed failure.
    pub fn full_reply(&self) -> &CallReply {
        &self.full
    }
    /// Borrow the exact returned UTF8 region; XML grammar validation belongs to the later Document consumer.
    pub fn xml_result(&self) -> RetrievalResult<Option<&str>> {
        match &self.region {
            Err(error) => Err(*error),
            Ok(None) => Ok(None),
            Ok(Some(range)) => {
                let output = self
                    .full
                    .output(0)
                    .ok_or(RetrievalError::InvalidDimensions)?;
                let bytes = output
                    .expose_stored_prefix()?
                    .get(range.clone())
                    .ok_or(RetrievalError::InvalidDimensions)?;
                Ok(Some(
                    std::str::from_utf8(bytes).map_err(|_| RetrievalError::InvalidUtf8)?,
                ))
            }
        }
    }
}
macro_rules! redacted {($($t:ty),*)=>{$(impl fmt::Debug for $t{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($t)," { redacted }"))}}impl fmt::Display for $t{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($t)," { redacted }"))}})*};}
redacted!(
    PreparedSize,
    SizePlan,
    SizeReply,
    PreparedFull,
    FullPlan,
    DefinitionReply
);

/// Build only the receiver-eight stage; all subsequent size decisions require its actual reply.
pub fn prepare_size(
    target: CommandName,
    capabilities: HostCapabilities,
    option: MessageOption,
    budget: &mut Budget,
) -> super::error::Result<PreparedSize> {
    let request = prepare_receiver(&target, 8, capabilities, option, budget)?;
    Ok(PreparedSize {
        request,
        plan: SizePlan {
            target,
            capabilities,
            option,
        },
    })
}
/// Validate and encode the fixed six parameters without a full receiver allocation on the request side.
fn prepare_receiver(
    target: &CommandName,
    capacity: usize,
    capabilities: HostCapabilities,
    option: MessageOption,
    budget: &mut Budget,
) -> super::error::Result<PreparedRequest> {
    let receiver = u32::try_from(capacity).map_err(|_| ErrorKind::Overflow)?;
    if capacity < 8 {
        return Err(ErrorKind::InvalidWidth.into());
    }
    budget.limits().check(Resource::ArgumentBytes, capacity)?;
    let count = budget
        .used(Resource::Arguments)
        .checked_add(6)
        .ok_or(ErrorKind::Overflow)?;
    budget.limits().check(Resource::Arguments, count)?;
    let logical = capacity.checked_add(44).ok_or(ErrorKind::Overflow)?;
    budget.limits().check(Resource::TotalBytes, logical)?;
    let codec = StrictCodec::new(capabilities.job_ccsid).map_err(text_error)?;
    let object = wire::encoded_name(codec, target.object().name().expose())?;
    let library = wire::encoded_name(
        codec,
        match target.object().library() {
            Library::Name(v) => v.expose(),
            Library::LibraryList => "*LIBL",
            Library::Current => "*CURLIB",
        },
    )?;
    wire::encoded_name(codec, "QSYS")?;
    wire::encoded_name(codec, "QCDRCMDD")?;
    let metadata = 6usize
        .checked_mul(std::mem::size_of::<Parameter>())
        .ok_or(ErrorKind::Overflow)?;
    budget.charge(Resource::TotalBytes, metadata)?;
    let mut parameters = Vec::new();
    parameters
        .try_reserve_exact(6)
        .map_err(|_| ErrorKind::AllocationFailed)?;
    let mut qualified = budget.bytes(20)?;
    qualified[..10].copy_from_slice(&*object);
    qualified[10..].copy_from_slice(&*library);
    parameters.push(Parameter::input(SecretBytes::new(std::mem::take(
        &mut *qualified,
    ))));
    parameters.push(Parameter::input(input(&receiver.to_be_bytes(), budget)?));
    parameters.push(Parameter::input(format_input("DEST0100", budget)?));
    parameters.push(Parameter::output(capacity)?);
    parameters.push(Parameter::input(format_input("CMDD0100", budget)?));
    parameters.push(Parameter::input(input(&[0; 4], budget)?));
    budget.charge(Resource::TotalBytes, 12)?;
    let program = ProgramName::new(QualifiedObject::new(
        Library::Name(ObjectName::new("QSYS")?),
        ObjectName::new("QCDRCMDD")?,
    ));
    wire::prepare_program(program, parameters, capabilities, option, budget)
}
/// Copy a small input once into a charged erasing owner, consumed by the normal request producer.
fn input(bytes: &[u8], budget: &mut Budget) -> super::error::Result<SecretBytes> {
    let mut owner = budget.bytes(bytes.len())?;
    owner.copy_from_slice(bytes);
    Ok(SecretBytes::new(std::mem::take(&mut *owner)))
}
/// Format identifiers use fixed CCSID37 independently from the target's job CCSID.
fn format_input(text: &str, budget: &mut Budget) -> super::error::Result<SecretBytes> {
    let codec = StrictCodec::new(37).map_err(text_error)?;
    let n = codec.encoded_len(text).map_err(text_error)?;
    let mut owner = budget.bytes(n)?;
    codec.encode_into(text, &mut owner).map_err(text_error)?;
    Ok(SecretBytes::new(std::mem::take(&mut *owner)))
}

impl SizePlan {
    /// Consume the first reply once; even failed full-request preflight preserves that reply.
    pub fn decode(self, reply: CallReply, budget: &mut Budget) -> SizeReply {
        let next = self.prepare_next(&reply, budget);
        SizeReply { reply, next }
    }
    /// Keep size hints distinct from XML length and from the larger Source receiver reservation.
    fn prepare_next(
        &self,
        reply: &CallReply,
        budget: &mut Budget,
    ) -> RetrievalResult<Option<PreparedFull>> {
        let Some((returned, available)) = receiver_header(reply, 8)? else {
            return Ok(None);
        };
        if returned != 0 {
            return Err(RetrievalError::InvalidDimensions);
        }
        if available == 0 || available == 8 {
            return Err(RetrievalError::EmptyDefinition);
        }
        if available < 8 {
            return Err(RetrievalError::InvalidDimensions);
        }
        let capacity = available
            .checked_add(8)
            .ok_or_else(|| RetrievalError::Program(ErrorKind::Overflow.into()))?
            as usize;
        budget
            .limits()
            .check(Resource::XmlBytes, (available - 8) as usize)?;
        let request = prepare_receiver(
            &self.target,
            capacity,
            self.capabilities,
            self.option,
            budget,
        )?;
        Ok(Some(PreparedFull {
            request,
            plan: FullPlan {
                capacity,
                first_available: available,
                limits: *budget.limits(),
            },
        }))
    }
}
impl FullPlan {
    /// Consume the final stage and retain both raw frames on every typed outcome; there is no next-request API.
    pub fn decode(self, size: CallReply, full: CallReply) -> DefinitionReply {
        let region = self.interpret(&size, &full);
        DefinitionReply { size, full, region }
    }
    /// A fitting change is acceptable; the size call never proved an atomic definition snapshot.
    fn interpret(
        &self,
        size: &CallReply,
        full: &CallReply,
    ) -> RetrievalResult<Option<Range<usize>>> {
        if receiver_header(size, 8)? != Some((0, self.first_available)) {
            return Err(RetrievalError::InvalidDimensions);
        }
        let Some((returned, available)) = receiver_header(full, self.capacity)? else {
            return Ok(None);
        };
        if available == 0 && returned == 0 {
            return Err(RetrievalError::EmptyDefinition);
        }
        let end = returned
            .checked_add(8)
            .ok_or_else(|| RetrievalError::Program(ErrorKind::Overflow.into()))?
            as usize;
        if available < 8 || end > available as usize {
            return Err(RetrievalError::InvalidDimensions);
        }
        if available as usize > self.capacity {
            return Err(RetrievalError::ChangedDefinition);
        }
        if returned == 0 {
            return Err(RetrievalError::EmptyDefinition);
        }
        // QCDRCMDD returns all CDML or none; a fitting receiver cannot justify a partial typed document.
        // The header-inclusive available and body-only returned differ by eight (parent research L7).
        if end != available as usize {
            return Err(RetrievalError::InvalidDimensions);
        }
        let output = full.output(0).ok_or(RetrievalError::InvalidDimensions)?;
        if end > output.actual_len().ok_or(RetrievalError::Unsupported)? || end > self.capacity {
            return Err(RetrievalError::InvalidDimensions);
        }
        self.limits.check(Resource::XmlBytes, returned as usize)?;
        let prefix = output.expose_stored_prefix()?;
        let xml = prefix
            .get(8..end)
            .ok_or(RetrievalError::InvalidDimensions)?;
        std::str::from_utf8(xml).map_err(|_| RetrievalError::InvalidUtf8)?;
        Ok(Some(8..end))
    }
}
/// Validate the one receiver mapping and read its header, filling only the fixed logical zero suffix.
fn receiver_header(reply: &CallReply, capacity: usize) -> RetrievalResult<Option<(u32, u32)>> {
    if !matches!(reply.header().request_id(), 0x8003 | 0x9003) {
        return Err(RetrievalError::InvalidDimensions);
    }
    if reply.return_code() != 0 {
        return Ok(None);
    }
    if reply.interpretation() != Interpretation::Supported {
        return Err(RetrievalError::Unsupported);
    }
    if reply.output_count() != 1 {
        return Err(RetrievalError::InvalidDimensions);
    }
    let output = reply.output(0).ok_or(RetrievalError::InvalidDimensions)?;
    if output.argument_index() != 3 || output.requested_capacity() != capacity {
        return Err(RetrievalError::InvalidDimensions);
    }
    let actual = output.actual_len().ok_or(RetrievalError::Unsupported)?;
    if actual < 8 || actual > capacity {
        return Err(RetrievalError::InvalidDimensions);
    }
    let prefix = output.expose_stored_prefix()?;
    let mut header = Zeroizing::new([0u8; 8]);
    let length = prefix.len().min(8);
    header[..length].copy_from_slice(&prefix[..length]);
    Ok(Some((
        u32::from_be_bytes(header[..4].try_into().expect("fixed header")),
        u32::from_be_bytes(header[4..].try_into().expect("fixed header")),
    )))
}
