//! Pure QZRUCLSP ABI preparation reuses the normal program request and reply owners; it performs no I/O.
//! ACS RemoteCommandImplRemote.runServiceProgram / ServiceProgramCall.run facts:
//! 20261116-native-hostserver-program F9/F10/N3 and design service-program consumer.
use super::{
    HostCapabilities, Parameter, PassMode,
    error::{ErrorKind, ProgramError, Result},
    limits::{Budget, Resource},
    names::{Library, ObjectName, ProcedureName, ProgramName, QualifiedObject, ServiceProgramName},
    wire::{
        self, BindableRequest, CallReply, Interpretation, MessageOption, Output, PreparedRequest,
        ReplyPlan,
    },
};
use crate::secret::SecretBytes;
use std::fmt;
use ts5250_ebcdic::strict::StrictCodec;
use zeroize::{Zeroize, Zeroizing};
/// Native return formats are the actual ABI values, with no legacy public integer-one alias.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceReturn {
    Void,
    IntegerWithErrno,
}
impl ServiceReturn {
    /// Inspect the actual QZRUCLSP return format.
    pub const fn wire_value(self) -> u32 {
        match self {
            Self::Void => 0,
            Self::IntegerWithErrno => 3,
        }
    }
    /// Inspect the output region size required even by a void procedure.
    pub const fn output_capacity(self) -> usize {
        match self {
            Self::Void => 4,
            Self::IntegerWithErrno => 8,
        }
    }
}
impl TryFrom<u32> for ServiceReturn {
    type Error = ProgramError;
    fn try_from(n: u32) -> Result<Self> {
        match n {
            0 => Ok(Self::Void),
            3 => Ok(Self::IntegerWithErrno),
            _ => Err(ErrorKind::InvalidValue.into()),
        }
    }
}
/// Service options contain only explicit non-content policy.
#[derive(Clone, Copy, Debug)]
pub struct ServiceOptions {
    pub returns: ServiceReturn,
    pub align: bool,
    pub messages: MessageOption,
}
impl Default for ServiceOptions {
    fn default() -> Self {
        Self {
            returns: ServiceReturn::Void,
            align: false,
            messages: MessageOption::All,
        }
    }
}
/// A prepared service reuses its single normal-program frame, without retaining names or user input values.
pub struct PreparedService {
    frame: BindableRequest,
    reply: ServiceReplyPlan,
}
impl PreparedService {
    /// Inspect final wire size before taking a transport lease.
    pub fn frame_len(&self) -> usize {
        self.frame.frame_len()
    }
    /// Inspect non-content reply expectations before sending.
    pub fn reply_plan(&self) -> &ServiceReplyPlan {
        &self.reply
    }
    /// Move the sole reply plan outside the lease factory; no metadata clone or allocation is needed.
    pub fn into_parts(self) -> (ServiceReplyPlan, BindableRequest) {
        (self.reply, self.frame)
    }
}
/// ABI expectations own the ordinary program mapping exactly once.
#[derive(Debug)]
pub struct ServiceReplyPlan {
    program: ReplyPlan,
    returns: ServiceReturn,
    error_capacity: usize,
    prefix_bytes: usize,
}
impl ServiceReplyPlan {
    /// Borrow the same mapping for ordinary terminal program decoding.
    pub fn program_reply_plan(&self) -> &ReplyPlan {
        &self.program
    }
    /// Inspect required error output capacity, including alignment padding.
    pub const fn error_capacity(&self) -> usize {
        self.error_capacity
    }
    /// Inspect the return format requested by this call.
    pub const fn returns(&self) -> ServiceReturn {
        self.returns
    }
    /// Inspect logical ABI prefix size, independently of zero omission on the wire.
    pub const fn prefix_bytes(&self) -> usize {
        self.prefix_bytes
    }
    /// Preserve raw even when exact dimensions, mapping or known envelope checks reject typed interpretation.
    pub fn decode(self, reply: CallReply) -> ServiceReply {
        let value_result = self.decode_values(&reply);
        ServiceReply {
            reply,
            value_result,
        }
    }
    /// Interpret only a known successful host envelope; API refusal is separate from an integer result or errno.
    fn decode_values(&self, reply: &CallReply) -> Result<Option<ServiceValues>> {
        if reply.return_code() != 0 {
            return Ok(None);
        }
        if reply.interpretation() != Interpretation::Supported {
            return Err(ErrorKind::Unsupported.into());
        }
        if reply.output_count() != self.program.outputs().len() {
            return Err(ErrorKind::InvalidRecord.into());
        }
        for (i, expected) in self.program.outputs().iter().enumerate() {
            let output = reply.output(i).ok_or(ErrorKind::InvalidRecord)?;
            if output.argument_index() != expected.index
                || output.requested_capacity() != expected.requested_capacity
            {
                return Err(ErrorKind::InvalidRecord.into());
            }
        }
        let error = reply.output(0).ok_or(ErrorKind::InvalidRecord)?;
        let returned = reply.output(1).ok_or(ErrorKind::InvalidRecord)?;
        if error.argument_index() != 5
            || returned.argument_index() != 6
            || error.requested_capacity() != self.error_capacity
            || returned.requested_capacity() != self.returns.output_capacity()
        {
            return Err(ErrorKind::InvalidRecord.into());
        }
        if error.actual_len() != Some(self.error_capacity) {
            return Err(ErrorKind::InvalidWidth.into());
        }
        let mut error_bytes = Zeroizing::new([0u8; 23]);
        let mut return_bytes = Zeroizing::new([0u8; 8]);
        error.copy_into(&mut error_bytes[..self.error_capacity])?;
        let provided =
            u32::from_be_bytes(error_bytes[..4].try_into().expect("checked error prefix"));
        let available =
            u32::from_be_bytes(error_bytes[4..8].try_into().expect("checked error prefix"));
        let value = if available != 0 {
            None
        } else {
            if returned.actual_len() != Some(self.returns.output_capacity()) {
                return Err(ErrorKind::InvalidWidth.into());
            }
            match self.returns {
                ServiceReturn::Void => Some(ServiceValue::Void),
                ServiceReturn::IntegerWithErrno => {
                    returned.copy_into(&mut *return_bytes)?;
                    Some(ServiceValue::IntegerWithErrno {
                        integer: i32::from_be_bytes(
                            return_bytes[..4].try_into().expect("checked return prefix"),
                        ),
                        errno: i32::from_be_bytes(
                            return_bytes[4..8].try_into().expect("checked errno prefix"),
                        ),
                    })
                }
            }
        };
        Ok(Some(ServiceValues {
            provided,
            available,
            value,
        }))
    }
}
/// Business return bits are exposed only through explicit inspection and erased from this owner on drop.
pub enum ServiceValue {
    Void,
    IntegerWithErrno { integer: i32, errno: i32 },
}
impl ServiceValue {
    /// Return an integer only for the explicitly requested integer ABI.
    pub fn integer(&self) -> Option<i32> {
        match self {
            Self::IntegerWithErrno { integer, .. } => Some(*integer),
            Self::Void => None,
        }
    }
    /// Retain nonzero errno as a fact, without inventing a procedure-specific success rule.
    pub fn errno(&self) -> Option<i32> {
        match self {
            Self::IntegerWithErrno { errno, .. } => Some(*errno),
            Self::Void => None,
        }
    }
}
impl Drop for ServiceValue {
    fn drop(&mut self) {
        if let Self::IntegerWithErrno { integer, errno } = self {
            integer.zeroize();
            errno.zeroize();
        }
    }
}
/// API rejection metadata is independent of the procedure's optional return value.
pub struct ServiceValues {
    provided: u32,
    available: u32,
    value: Option<ServiceValue>,
}
impl ServiceValues {
    /// Preserve the reported bytesProvided without asserting an unestablished equality rule.
    pub const fn api_bytes_provided(&self) -> u32 {
        self.provided
    }
    /// Nonzero bytesAvailable is an API refusal, not successful procedure execution.
    pub const fn api_bytes_available(&self) -> u32 {
        self.available
    }
    /// Inspect an explicit API refusal independently of host RC and errno.
    pub const fn api_rejected(&self) -> bool {
        self.available != 0
    }
    /// Borrow a business result only when the API did not report refusal.
    pub fn returned(&self) -> Option<&ServiceValue> {
        self.value.as_ref()
    }
}
/// Local typed failure never destroys the original host reply or its user output records.
pub struct ServiceReply {
    reply: CallReply,
    value_result: Result<Option<ServiceValues>>,
}
impl ServiceReply {
    /// Borrow all raw host records and diagnostics explicitly.
    pub fn reply(&self) -> &CallReply {
        &self.reply
    }
    /// Host refusal is None; malformed typed data is Err; API refusal remains Some with returned None.
    pub fn value_result(&self) -> Result<Option<&ServiceValues>> {
        self.value_result
            .as_ref()
            .map(|v| v.as_ref())
            .map_err(|e| *e)
    }
    /// Borrow returned user outputs after the two wrapper outputs; their original argument indices remain >=7.
    pub fn user_output(&self, index: usize) -> Option<Output<'_>> {
        self.reply.output(index.checked_add(2)?)
    }
    /// Transfer raw and typed interpretation separately, without allocation or content copies.
    pub fn into_parts(self) -> (CallReply, Result<Option<ServiceValues>>) {
        (self.reply, self.value_result)
    }
}
macro_rules! redacted {($($name:ty),*)=>{$(impl fmt::Debug for $name {fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($name)," { redacted }"))}}impl fmt::Display for $name{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($name)," { redacted }"))}})*};}
redacted!(PreparedService, ServiceValue, ServiceValues, ServiceReply);

/// Validate native service admission and all wrapper dimensions before allocating prefix or frame storage.
pub fn prepare_service(
    name: ServiceProgramName,
    procedure: ProcedureName,
    parameters: Vec<Parameter>,
    modes: &[PassMode],
    capabilities: HostCapabilities,
    options: ServiceOptions,
    budget: &mut Budget,
) -> Result<PreparedService> {
    capabilities.validate_parameters(&parameters, Some(modes), budget.limits())?;
    let count = parameters.len();
    let total_count = count.checked_add(7).ok_or(ErrorKind::Overflow)?;
    budget.limits().check(Resource::Arguments, total_count)?;
    if total_count > capabilities.program_arguments() {
        return Err(ErrorKind::UnsupportedCapability.into());
    }
    let argument_total = budget
        .used(Resource::Arguments)
        .checked_add(total_count)
        .ok_or(ErrorKind::Overflow)?;
    budget.limits().check(Resource::Arguments, argument_total)?;
    let codec = StrictCodec::new(capabilities.job_ccsid).map_err(super::values::text_error)?;
    // The wrapper target has its own ten-byte name constraint, even when the caller's shorter service names fit.
    wire::encoded_name(codec, "QSYS")?;
    wire::encoded_name(codec, "QZRUCLSP")?;
    let object = wire::encoded_name(codec, name.object().name().expose())?;
    let library = wire::encoded_name(
        codec,
        match name.object().library() {
            Library::Name(v) => v.expose(),
            Library::LibraryList => "*LIBL",
            Library::Current => "*CURLIB",
        },
    )?;
    let mode_bytes = count.checked_mul(4).ok_or(ErrorKind::Overflow)?;
    let return_capacity = options.returns.output_capacity();
    let base_prefix = 20usize
        .checked_add(procedure.expose().len())
        .and_then(|n| n.checked_add(4))
        .and_then(|n| n.checked_add(mode_bytes))
        .and_then(|n| n.checked_add(4 + 8 + return_capacity))
        .ok_or(ErrorKind::Overflow)?;
    let padding = if options.align && count > 0 {
        (16 - base_prefix % 16) % 16
    } else {
        0
    };
    let error_capacity = 8 + padding;
    let prefix_bytes = base_prefix + padding;
    let mut logical = prefix_bytes;
    let mut frame_len = 43usize
        + 7 * 12
        + 20
        + (procedure.expose().len() - 1)
        + if options.returns == ServiceReturn::Void {
            0
        } else {
            4
        };
    frame_len = frame_len
        .checked_add(mode_bytes)
        .and_then(|n| n.checked_add(if count == 0 { 0 } else { 4 }))
        .ok_or(ErrorKind::Overflow)?;
    let mut output_count = 2usize;
    for p in &parameters {
        let (input, output) = p.dimensions()?;
        logical = logical
            .checked_add(input)
            .and_then(|n| n.checked_add(output))
            .ok_or(ErrorKind::Overflow)?;
        frame_len = frame_len
            .checked_add(wire::parameter_record_length(
                p,
                capabilities.data_stream_level,
                budget.limits(),
            )?)
            .ok_or(ErrorKind::Overflow)?;
        if output > 0 {
            output_count = output_count.checked_add(1).ok_or(ErrorKind::Overflow)?;
        }
    }
    for dimension in [
        20,
        procedure.expose().len(),
        4,
        mode_bytes,
        4,
        error_capacity,
        return_capacity,
    ] {
        budget.limits().check(Resource::ArgumentBytes, dimension)?;
    }
    budget.limits().check(Resource::TotalBytes, logical)?;
    budget.limits().check(Resource::FrameBytes, frame_len)?;
    let vector_bytes = total_count
        .checked_mul(std::mem::size_of::<Parameter>())
        .ok_or(ErrorKind::Overflow)?;
    let prefix_alloc = 20usize
        .checked_add(4)
        .and_then(|n| n.checked_add(mode_bytes))
        .and_then(|n| n.checked_add(4 + 12))
        .ok_or(ErrorKind::Overflow)?;
    let reply_metadata = output_count
        .checked_mul(std::mem::size_of::<wire::OutputArgument>())
        .ok_or(ErrorKind::Overflow)?;
    let storage = vector_bytes
        .checked_add(prefix_alloc)
        .and_then(|n| n.checked_add(frame_len))
        .and_then(|n| n.checked_add(reply_metadata))
        .ok_or(ErrorKind::Overflow)?;
    budget.limits().check(
        Resource::TotalBytes,
        budget
            .used(Resource::TotalBytes)
            .checked_add(storage)
            .ok_or(ErrorKind::Overflow)?,
    )?;
    // Charge the new parameter vector and constant target names; caller-owned user inputs and procedure are moved, not reallocated.
    budget.charge(
        Resource::TotalBytes,
        vector_bytes.checked_add(12).ok_or(ErrorKind::Overflow)?,
    )?;
    let mut all = Vec::new();
    all.try_reserve_exact(total_count)
        .map_err(|_| ErrorKind::AllocationFailed)?;
    let mut qualified = budget.bytes(20)?;
    qualified[..10].copy_from_slice(&*object);
    qualified[10..].copy_from_slice(&*library);
    all.push(Parameter::input(SecretBytes::new(std::mem::take(
        &mut *qualified,
    ))));
    all.push(Parameter::input(procedure.into_bytes()));
    all.push(input_u32(options.returns.wire_value(), budget)?);
    let mut formats = budget.bytes(mode_bytes)?;
    for (chunk, mode) in formats.as_chunks_mut::<4>().0.iter_mut().zip(modes) {
        let value: u32 = match mode {
            PassMode::Reference => 2,
            PassMode::Value32 => 1,
        };
        chunk.copy_from_slice(&value.to_be_bytes());
    }
    all.push(Parameter::input(SecretBytes::new(std::mem::take(
        &mut *formats,
    ))));
    all.push(input_u32(count as u32, budget)?);
    all.push(Parameter::output(error_capacity)?);
    all.push(Parameter::output(return_capacity)?);
    all.extend(parameters);
    let target = ProgramName::new(QualifiedObject::new(
        Library::Name(ObjectName::new("QSYS")?),
        ObjectName::new("QZRUCLSP")?,
    ));
    let request: PreparedRequest =
        wire::prepare_program(target, all, capabilities, options.messages, budget)?;
    let (program, frame) = request.into_parts();
    Ok(PreparedService {
        frame,
        reply: ServiceReplyPlan {
            program,
            returns: options.returns,
            error_capacity,
            prefix_bytes,
        },
    })
}
/// Allocate an exact control word under the same call budget and transfer it directly to an input owner.
fn input_u32(value: u32, budget: &mut Budget) -> Result<Parameter> {
    let mut bytes = budget.bytes(4)?;
    bytes.copy_from_slice(&value.to_be_bytes());
    Ok(Parameter::input(SecretBytes::new(std::mem::take(
        &mut *bytes,
    ))))
}
