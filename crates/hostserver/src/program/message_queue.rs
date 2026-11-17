//! QMHRCVM/RCVM0200 pure planning and raw interpretation; never retries or synthesizes message text.
//! Facts: ACS MessageQueue.receive and ErrorCodeParameter default,
//! 20261116-native-hostserver-program F15/F16/L4/L5, child03 D1/D4/D27.
use super::{
    HostCapabilities, Parameter,
    error::{ErrorKind, Result},
    limits::{Budget, Resource},
    names::{Library, ObjectName, ProgramName, QualifiedObject, QueueName},
    values::text_error,
    wire::{self, BindableRequest, CallReply, Interpretation, MessageOption, ReplyPlan},
};
use crate::secret::SecretBytes;
use std::{fmt, ops::Range};
use ts5250_ebcdic::strict::StrictCodec;
use zeroize::Zeroizing;

/// Native nonreply selectors exclude Source's unsupported reply-message branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selector {
    Any,
    First,
    Last,
    Next,
    Previous,
}
/// A local Forever request still requires the later client's absolute operation deadline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    NoWait,
    Seconds(u32),
    Forever,
}
impl Wait {
    /// Validate the native positive-second bound before converting to signed BINARY(4).
    pub fn wire_value(self) -> Result<i32> {
        match self {
            Self::NoWait => Ok(0),
            Self::Forever => Ok(-1),
            Self::Seconds(n) if (1..=86400).contains(&n) => Ok(n as i32),
            _ => Err(ErrorKind::InvalidValue.into()),
        }
    }
}
/// Queue state changes are explicit caller choices and are never retried automatically.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Same,
    Old,
    Remove,
}
/// Four opaque host bytes have no numeric/zero/space normalization.
pub struct MessageKey {
    bytes: Zeroizing<[u8; 4]>,
}
impl MessageKey {
    /// Own an explicit key immediately, without interpreting any bit pattern.
    pub fn new(bytes: [u8; 4]) -> Self {
        Self {
            bytes: Zeroizing::new(bytes),
        }
    }
    /// Borrow a key only at an explicit caller boundary.
    pub fn expose(&self) -> &[u8; 4] {
        &self.bytes
    }
}
/// Absent and Beginning are different requests even where a caller-supplied key happens to be zero.
pub enum KeySelection {
    Absent,
    Beginning,
    Bytes(MessageKey),
}
/// Validated options own any secret key and do not expose mutable unchecked dimensions.
pub struct ReceiveOptions {
    capacity: usize,
    selector: Selector,
    key: KeySelection,
    wait: Wait,
    action: Action,
    ccsid: Option<u32>,
    messages: MessageOption,
}
impl ReceiveOptions {
    /// Reject contradictory key/selector/wait requests before any frame or prefix allocation.
    pub fn new(
        capacity: usize,
        selector: Selector,
        key: KeySelection,
        wait: Wait,
        action: Action,
    ) -> Result<Self> {
        let options = Self {
            capacity,
            selector,
            key,
            wait,
            action,
            ccsid: None,
            messages: MessageOption::All,
        };
        options.validate()?;
        Ok(options)
    }
    /// Add an explicit signed-BINARY(4) CCSID; native codec support is not the host's validity policy.
    pub fn with_conversion_ccsid(mut self, ccsid: u32) -> Result<Self> {
        i32::try_from(ccsid).map_err(|_| ErrorKind::InvalidValue)?;
        self.ccsid = Some(ccsid);
        Ok(self)
    }
    /// Select normal program diagnostic policy without changing queue selection semantics.
    pub fn with_messages(mut self, messages: MessageOption) -> Self {
        self.messages = messages;
        self
    }
    /// Inspect the requested receiver separately from any returned size.
    pub const fn receiver_capacity(&self) -> usize {
        self.capacity
    }
    /// Recheck dimensions at preparation so future constructors cannot bypass native admission.
    fn validate(&self) -> Result<()> {
        if !(176..=8 << 20).contains(&self.capacity) {
            return Err(ErrorKind::InvalidWidth.into());
        }
        self.wait.wire_value()?;
        let absent = matches!(self.key, KeySelection::Absent);
        if (matches!(self.key, KeySelection::Beginning)
            && !matches!(self.selector, Selector::Next | Selector::Previous))
            || (matches!(self.selector, Selector::First | Selector::Last) && !absent)
            || (matches!(self.selector, Selector::Next | Selector::Previous) && absent)
            || (!absent && self.wait != Wait::NoWait)
        {
            return Err(ErrorKind::InvalidParameter.into());
        }
        Ok(())
    }
}
/// A single preflighted normal program frame and its output mapping can be split before leasing.
pub struct PreparedReceive {
    frame: BindableRequest,
    plan: QueueReplyPlan,
}
impl PreparedReceive {
    /// Inspect total wire bytes without exposing queue names or keys.
    pub fn frame_len(&self) -> usize {
        self.frame.frame_len()
    }
    /// Borrow the exact ordinary program mapping for decode_call.
    pub fn reply_plan(&self) -> &QueueReplyPlan {
        &self.plan
    }
    /// Move frame and typed plan without cloning secret buffers.
    pub fn into_parts(self) -> (QueueReplyPlan, BindableRequest) {
        (self.plan, self.frame)
    }
}
/// Only fixed nonsecret expectations survive request preparation.
pub struct QueueReplyPlan {
    program: ReplyPlan,
    capacity: usize,
    action: Action,
}
impl QueueReplyPlan {
    /// Use the existing terminal program decoder instead of inventing a queue transport.
    pub fn program_reply_plan(&self) -> &ReplyPlan {
        &self.program
    }
    /// Keep raw on API refusal, host refusal, partial data and every local typed failure.
    pub fn decode(self, reply: CallReply, budget: &mut Budget) -> QueueReply {
        let mut api = None;
        let mut image = None;
        let value = self.interpret(&reply, budget, &mut api, &mut image);
        QueueReply {
            reply,
            api,
            image,
            value,
            action: self.action,
        }
    }
    /// Validate all mappings/regions before any optional returned-only materialization.
    fn interpret(
        &self,
        reply: &CallReply,
        budget: &mut Budget,
        api: &mut Option<ApiError>,
        image: &mut Option<SecretBytes>,
    ) -> Result<Option<Decoded>> {
        if !matches!(reply.header().request_id(), 0x8003 | 0x9003) {
            return Err(ErrorKind::UnexpectedReply.into());
        }
        if reply.return_code() != 0 {
            return Ok(None);
        }
        if reply.interpretation() != Interpretation::Supported {
            return Err(ErrorKind::Unsupported.into());
        }
        if reply.output_count() != 2 {
            return Err(ErrorKind::InvalidRecord.into());
        }
        let receiver = reply.output(0).ok_or(ErrorKind::InvalidRecord)?;
        let error = reply.output(1).ok_or(ErrorKind::InvalidRecord)?;
        if receiver.argument_index() != 0
            || receiver.requested_capacity() != self.capacity
            || error.argument_index() != 8
            || error.requested_capacity() != 8
            || error.actual_len() != Some(8)
        {
            return Err(ErrorKind::InvalidRecord.into());
        }
        let mut bytes = Zeroizing::new([0u8; 8]);
        error.copy_into(&mut *bytes)?;
        let status = ApiError {
            provided: u32::from_be_bytes(bytes[..4].try_into().expect("fixed error")),
            available: u32::from_be_bytes(bytes[4..].try_into().expect("fixed error")),
        };
        *api = Some(status);
        if status.available != 0 {
            return Ok(Some(Decoded::ApiFailure));
        }
        let actual = receiver.actual_len().ok_or(ErrorKind::Unsupported)?;
        if actual < 8 || actual > self.capacity {
            return Err(ErrorKind::InvalidWidth.into());
        }
        receiver.copy_range_into(0..8, &mut *bytes)?;
        let returned = u32::from_be_bytes(bytes[..4].try_into().expect("header")) as usize;
        let available = u32::from_be_bytes(bytes[4..].try_into().expect("header")) as usize;
        if returned == 8 && available == 0 {
            return Ok(Some(Decoded::Empty));
        }
        if returned < 176 || returned > available || returned > actual || returned > self.capacity {
            return Err(ErrorKind::InvalidRecord.into());
        }
        budget.limits().check(Resource::ArgumentBytes, returned)?;
        let mut fixed = Zeroizing::new([0u8; 176]);
        receiver.copy_range_into(0..176, &mut *fixed)?;
        let pairs = [
            (be32(&fixed[..], 152), be32(&fixed[..], 156)),
            (be32(&fixed[..], 160), be32(&fixed[..], 164)),
            (be32(&fixed[..], 168), be32(&fixed[..], 172)),
        ];
        let mut at = 176usize;
        let mut ranges: [Range<usize>; 3] = std::array::from_fn(|_| 0..0);
        for (range, (count, total)) in ranges.iter_mut().zip(pairs) {
            if count > total {
                return Err(ErrorKind::InvalidRecord.into());
            }
            let end = at.checked_add(count as usize).ok_or(ErrorKind::Overflow)?;
            if end > returned {
                return Err(ErrorKind::InvalidRecord.into());
            }
            *range = at..end;
            at = end;
        }
        let descriptor = Descriptor {
            returned,
            available,
            severity: be32(&fixed[..], 8),
            text_conversion: be32(&fixed[..], 127) as i32,
            data_conversion: be32(&fixed[..], 131) as i32,
            text_ccsid: be32(&fixed[..], 144),
            data_ccsid: be32(&fixed[..], 148),
            lengths: pairs,
            ranges,
            tail: at..returned,
        };
        if receiver.expose_stored_prefix()?.len() < returned {
            let mut owned = budget.bytes(returned)?;
            receiver.copy_range_into(0..returned, &mut owned)?;
            *image = Some(SecretBytes::new(std::mem::take(&mut *owned)));
        }
        Ok(Some(Decoded::Message(descriptor)))
    }
}
/// API byte counts remain facts; provided is not inferred to be eight or used as a success signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApiError {
    pub provided: u32,
    pub available: u32,
}
/// A part can be successfully returned only in part; no missing bytes are invented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartLengths {
    pub returned: u32,
    pub available: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Data,
    Text,
    Help,
}
impl Part {
    /// Map a closed part selector to its validated range slot.
    fn index(self) -> usize {
        match self {
            Self::Data => 0,
            Self::Text => 1,
            Self::Help => 2,
        }
    }
}
/// Fixed receiver fields remain raw bytes, including dates, conversion statuses and unknown identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Id,
    Type,
    Key,
    File,
    SpecifiedLibrary,
    UsedLibrary,
    Job,
    User,
    JobNumber,
    SendingProgram,
    SendingInstruction,
    Date,
    Time,
    ReceivingProgram,
    ReceivingInstruction,
    SendingType,
    ReceivingType,
    Reserved,
    Alert,
}
impl Field {
    /// Fixed byte ranges are independent of any text decoder or job CCSID.
    fn range(self) -> Range<usize> {
        match self {
            Self::Id => 12..19,
            Self::Type => 19..21,
            Self::Key => 21..25,
            Self::File => 25..35,
            Self::SpecifiedLibrary => 35..45,
            Self::UsedLibrary => 45..55,
            Self::Job => 55..65,
            Self::User => 65..75,
            Self::JobNumber => 75..81,
            Self::SendingProgram => 81..93,
            Self::SendingInstruction => 93..97,
            Self::Date => 97..104,
            Self::Time => 104..110,
            Self::ReceivingProgram => 110..120,
            Self::ReceivingInstruction => 120..124,
            Self::SendingType => 124..125,
            Self::ReceivingType => 125..126,
            Self::Reserved => 126..127,
            Self::Alert => 135..144,
        }
    }
}
struct Descriptor {
    returned: usize,
    available: usize,
    severity: u32,
    text_conversion: i32,
    data_conversion: i32,
    text_ccsid: u32,
    data_ccsid: u32,
    lengths: [(u32, u32); 3],
    ranges: [Range<usize>; 3],
    tail: Range<usize>,
}
enum Decoded {
    ApiFailure,
    Empty,
    Message(Descriptor),
}
/// The receiver optionally owns only its returned image, never a full-capacity copy.
pub struct QueueReply {
    reply: CallReply,
    api: Option<ApiError>,
    image: Option<SecretBytes>,
    value: Result<Option<Decoded>>,
    action: Action,
}
impl QueueReply {
    /// Borrow every original record/diagnostic even when typed interpretation failed.
    pub fn reply(&self) -> &CallReply {
        &self.reply
    }
    /// API counts can remain available even when a separate message region is malformed.
    pub const fn api_error(&self) -> Option<ApiError> {
        self.api
    }
    /// Host refusal is None, while empty/API-error/message are separate typed views.
    pub fn value_result(&self) -> Result<Option<QueueValue<'_>>> {
        self.value
            .as_ref()
            .map(|v| v.as_ref().map(|value| QueueValue { owner: self, value }))
            .map_err(|e| *e)
    }
    /// Resolve a validated returned region to the original prefix or the one optional materialized image.
    fn image(&self) -> &[u8] {
        if let Some(image) = &self.image {
            return image.expose();
        }
        self.reply
            .output(0)
            .expect("validated receiver")
            .expose_stored_prefix()
            .expect("validated prefix")
    }
}
/// No string fallback or eager CCSID conversion is performed by this borrowed typed result.
pub struct QueueValue<'a> {
    owner: &'a QueueReply,
    value: &'a Decoded,
}
impl<'a> QueueValue<'a> {
    /// Distinguish successful empty from API refusal without guessing from message text.
    pub fn is_empty(&self) -> bool {
        matches!(self.value, Decoded::Empty)
    }
    /// API refusal is independent from host RC and message business content.
    pub fn is_api_failure(&self) -> bool {
        matches!(self.value, Decoded::ApiFailure)
    }
    /// Only an actual message exposes fixed/variable fields.
    pub fn message(&self) -> Option<QueueMessage<'a>> {
        match self.value {
            Decoded::Message(descriptor) => Some(QueueMessage {
                owner: self.owner,
                descriptor,
            }),
            _ => None,
        }
    }
}
/// A message is a checked raw view; only non-content metadata has numeric getters.
pub struct QueueMessage<'a> {
    owner: &'a QueueReply,
    descriptor: &'a Descriptor,
}
impl<'a> QueueMessage<'a> {
    /// Inspect total returned bytes independently from the larger available amount.
    pub fn returned_bytes(&self) -> usize {
        self.descriptor.returned
    }
    /// Inspect total bytes available without implying a second receive.
    pub fn available_bytes(&self) -> usize {
        self.descriptor.available
    }
    /// Mark successful partial content rather than filling absent text/data/help.
    pub fn partial(&self) -> bool {
        self.descriptor.returned < self.descriptor.available
            || self.descriptor.lengths.iter().any(|(n, a)| n < a)
    }
    /// Preserve severity bits without imposing a source-unconfirmed range.
    pub fn severity(&self) -> u32 {
        self.descriptor.severity
    }
    /// Preserve the unaligned signed conversion status exactly.
    pub fn text_conversion_status(&self) -> i32 {
        self.descriptor.text_conversion
    }
    /// Preserve the independent substitution-data conversion status exactly.
    pub fn data_conversion_status(&self) -> i32 {
        self.descriptor.data_conversion
    }
    /// Return opaque metadata, including CCSID65535, without native codec admission.
    pub fn text_ccsid(&self) -> u32 {
        self.descriptor.text_ccsid
    }
    /// Return the separate raw-data CCSID metadata.
    pub fn data_ccsid(&self) -> u32 {
        self.descriptor.data_ccsid
    }
    /// Inspect returned and available lengths for one variable part.
    pub fn lengths(&self, part: Part) -> PartLengths {
        let (returned, available) = self.descriptor.lengths[part.index()];
        PartLengths {
            returned,
            available,
        }
    }
    /// Borrow exactly returned bytes; data is never substituted for missing text.
    pub fn expose_part(&self, part: Part) -> &'a [u8] {
        &self.owner.image()[self.descriptor.ranges[part.index()].clone()]
    }
    /// Borrow fixed identifier/date/type bytes without decoding or trimming them.
    pub fn expose_field(&self, field: Field) -> &'a [u8] {
        &self.owner.image()[field.range()]
    }
    /// Preserve unknown returned tail bytes after the three known variable regions.
    pub fn expose_tail(&self) -> &'a [u8] {
        &self.owner.image()[self.descriptor.tail.clone()]
    }
    /// Remove invalidates usability; the raw returned key remains separately borrowable.
    pub fn key(&self) -> ReturnedKey<'a> {
        if self.owner.action == Action::Remove {
            ReturnedKey::Invalidated
        } else {
            ReturnedKey::Usable(KeyRef {
                bytes: self.expose_raw_key(),
            })
        }
    }
    /// Borrow the four original returned key bytes even after Remove.
    pub fn expose_raw_key(&self) -> &'a [u8; 4] {
        self.expose_field(Field::Key)
            .try_into()
            .expect("fixed key range")
    }
}
/// A key view can be explicitly copied into another erasing key owner for a later caller-selected request.
pub struct KeyRef<'a> {
    bytes: &'a [u8; 4],
}
impl KeyRef<'_> {
    /// Borrow exact host key bytes without automatic numeric formatting.
    pub fn expose(&self) -> &[u8; 4] {
        self.bytes
    }
    /// Make an explicit fixed-size secret owner, never an implicit Clone.
    pub fn to_owned(&self) -> MessageKey {
        MessageKey::new(*self.bytes)
    }
}
pub enum ReturnedKey<'a> {
    Usable(KeyRef<'a>),
    Invalidated,
}
macro_rules! redacted {($($t:ty),*)=>{$(impl fmt::Debug for $t{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($t)," { redacted }"))}}impl fmt::Display for $t{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str(concat!(stringify!($t)," { redacted }"))}})*};}
redacted!(
    MessageKey,
    KeySelection,
    ReceiveOptions,
    PreparedReceive,
    QueueReplyPlan,
    QueueReply,
    QueueValue<'_>,
    QueueMessage<'_>,
    KeyRef<'_>,
    ReturnedKey<'_>
);
/// Read only already checked fixed-width metadata; receiver byte content never enters an error.
fn be32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("fixed receiver"),
    )
}

/// Prepare exactly one normal program call; no receive size query, retry, or deadline owner is added here.
pub fn prepare_receive(
    name: QueueName,
    options: ReceiveOptions,
    capabilities: HostCapabilities,
    budget: &mut Budget,
) -> Result<PreparedReceive> {
    options.validate()?;
    budget
        .limits()
        .check(Resource::ArgumentBytes, options.capacity)?;
    let count = 9 + usize::from(options.ccsid.is_some());
    let total = budget
        .used(Resource::Arguments)
        .checked_add(count)
        .ok_or(ErrorKind::Overflow)?;
    budget.limits().check(Resource::Arguments, total)?;
    if count > capabilities.program_arguments() {
        return Err(ErrorKind::UnsupportedCapability.into());
    }
    budget.limits().check(
        Resource::TotalBytes,
        options
            .capacity
            .checked_add(72 + usize::from(options.ccsid.is_some()) * 4)
            .ok_or(ErrorKind::Overflow)?,
    )?;
    let codec = StrictCodec::new(capabilities.job_ccsid).map_err(text_error)?;
    let object = wire::encoded_name(codec, name.object().name().expose())?;
    let library = wire::encoded_name(
        codec,
        match name.object().library() {
            Library::Name(v) => v.expose(),
            Library::LibraryList => "*LIBL",
            Library::Current => "*CURLIB",
        },
    )?;
    wire::encoded_name(codec, "QSYS")?;
    wire::encoded_name(codec, "QMHRCVM")?;
    let fixed = StrictCodec::new(37).map_err(text_error)?;
    let selector = wire::encoded_name(
        fixed,
        match options.selector {
            Selector::Any => "*ANY",
            Selector::First => "*FIRST",
            Selector::Last => "*LAST",
            Selector::Next => "*NEXT",
            Selector::Previous => "*PRV",
        },
    )?;
    let action = wire::encoded_name(
        fixed,
        match options.action {
            Action::Same => "*SAME",
            Action::Old => "*OLD",
            Action::Remove => "*REMOVE",
        },
    )?;
    budget.charge(
        Resource::TotalBytes,
        count
            .checked_mul(std::mem::size_of::<Parameter>())
            .ok_or(ErrorKind::Overflow)?,
    )?;
    let mut parameters = Vec::new();
    parameters
        .try_reserve_exact(count)
        .map_err(|_| ErrorKind::AllocationFailed)?;
    parameters.push(Parameter::output(options.capacity)?);
    parameters.push(Parameter::input(input(
        &(options.capacity as i32).to_be_bytes(),
        budget,
    )?));
    let mut format = budget.bytes(8)?;
    fixed
        .encode_into("RCVM0200", &mut format)
        .map_err(text_error)?;
    parameters.push(Parameter::input(SecretBytes::new(std::mem::take(
        &mut *format,
    ))));
    let mut target = budget.bytes(20)?;
    target[..10].copy_from_slice(&*object);
    target[10..].copy_from_slice(&*library);
    parameters.push(Parameter::input(SecretBytes::new(std::mem::take(
        &mut *target,
    ))));
    parameters.push(Parameter::input(input(&*selector, budget)?));
    let key = match &options.key {
        KeySelection::Absent => &[0x40; 4],
        KeySelection::Beginning => &[0; 4],
        KeySelection::Bytes(key) => key.expose(),
    };
    parameters.push(Parameter::input(input(key, budget)?));
    parameters.push(Parameter::input(input(
        &options.wait.wire_value()?.to_be_bytes(),
        budget,
    )?));
    parameters.push(Parameter::input(input(&*action, budget)?));
    // Source ErrorCodeParameter default starts with four zero input bytes, not provided=8.
    parameters.push(Parameter::input_output(input(&[0; 4], budget)?, 8)?);
    if let Some(ccsid) = options.ccsid {
        parameters.push(Parameter::input(input(
            &(ccsid as i32).to_be_bytes(),
            budget,
        )?));
    }
    budget.charge(Resource::TotalBytes, 11)?;
    let target = ProgramName::new(QualifiedObject::new(
        Library::Name(ObjectName::new("QSYS")?),
        ObjectName::new("QMHRCVM")?,
    ));
    let request =
        wire::prepare_program(target, parameters, capabilities, options.messages, budget)?;
    let (program, frame) = request.into_parts();
    Ok(PreparedReceive {
        frame,
        plan: QueueReplyPlan {
            program,
            capacity: options.capacity,
            action: options.action,
        },
    })
}
/// Prefix inputs are copied only into charged erasing owners consumed by the ordinary request encoder.
fn input(bytes: &[u8], budget: &mut Budget) -> Result<SecretBytes> {
    let mut owned = budget.bytes(bytes.len())?;
    owned.copy_from_slice(bytes);
    Ok(SecretBytes::new(std::mem::take(&mut *owned)))
}
