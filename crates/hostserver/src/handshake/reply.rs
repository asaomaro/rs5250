//! ACS reply-class facts are parsed by checked CP lookup, not their historical fixed offsets.
//! 20261116-native-hostserver-auth-core D2: missing metadata stays absent; a host failure is not a decode failure.
use super::{
    Service,
    diagnostic::{self, Descriptor, Diagnostics},
};
use crate::{
    error::{Error, ErrorKind},
    limits::WireLimits,
    secret::SecretBytes,
    wire::{FrameView, Header, Parameter, Parameters},
};
use std::{fmt, ops::Range};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyStatus {
    Success,
    HostFailure(u32),
}
impl ReplyStatus {
    /// Expose the raw host result without conflating nonzero values with local decode errors.
    pub const fn return_code(self) -> u32 {
        match self {
            Self::Success => 0,
            Self::HostFailure(code) => code,
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Attributes,
    Seed,
    Signon,
    Start,
}
impl Kind {
    fn known(self, cp: u16) -> bool {
        if matches!(cp, 0x112a | 0x112b) {
            return true;
        }
        match self {
            Self::Attributes => matches!(cp, 0x1101 | 0x1102 | 0x1103 | 0x1119 | 0x112e | 0x111f),
            Self::Seed => cp == 0x112e,
            Self::Signon => matches!(
                cp,
                0x1114 | 0x1104 | 0x1106 | 0x1107 | 0x1108 | 0x112c | 0x111f
            ),
            Self::Start => matches!(cp, 0x1104 | 0x111f),
        }
    }
}

struct Core {
    raw: SecretBytes,
    header: Header,
    limits: WireLimits,
    kind: Kind,
    status: ReplyStatus,
    parameter_count: usize,
    diagnostics: Vec<Descriptor>,
}
impl Core {
    /// Reborrow only the immutable frame admitted by decode; no public accessor can clear or alter this owner.
    fn parameters(&self) -> Parameters<'_> {
        FrameView::parse_exact(self.raw.expose(), self.limits)
            .expect("validated immutable reply")
            .parameters()
            .expect("validated immutable parameters")
    }
    fn data(&self, range: &Range<usize>) -> &[u8] {
        &self.raw.expose()[range.clone()]
    }
    fn text(&self, range: &Range<usize>) -> EncodedText<'_> {
        let data = self.data(range);
        EncodedText {
            ccsid: u32::from_be_bytes(data[..4].try_into().unwrap()),
            bytes: &data[4..],
        }
    }
}

/// Unknown CPs retain their original order and duplicates, including CPs known only to another reply kind.
pub struct UnknownParameters<'a> {
    parameters: Parameters<'a>,
    kind: Kind,
}
impl<'a> Iterator for UnknownParameters<'a> {
    type Item = Parameter<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        let kind = self.kind;
        self.parameters
            .by_ref()
            .find(|p| !kind.known(p.code_point()))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.parameters.len()))
    }
}
impl std::iter::FusedIterator for UnknownParameters<'_> {}
impl fmt::Debug for UnknownParameters<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UnknownParameters { redacted }")
    }
}

/// CCSID and raw contents remain separate; this view does not perform newline or lossy text conversion.
pub struct EncodedText<'a> {
    ccsid: u32,
    bytes: &'a [u8],
}
impl<'a> EncodedText<'a> {
    /// Return the field's explicit CCSID.
    pub const fn ccsid(&self) -> u32 {
        self.ccsid
    }
    /// Borrow raw bytes without implicit conversion or replacement.
    pub fn expose(&self) -> &'a [u8] {
        self.bytes
    }
}
impl fmt::Debug for EncodedText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("EncodedText { redacted }")
    }
}
impl fmt::Display for EncodedText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("EncodedText { redacted }")
    }
}

/// Raw calendar components; neither zero dates nor out-of-range components are normalized.
pub struct RawDate<'a> {
    bytes: &'a [u8],
}
impl<'a> RawDate<'a> {
    /// Borrow the complete received payload; only the first seven bytes have confirmed component semantics.
    pub fn expose(&self) -> &'a [u8] {
        self.bytes
    }
    /// Preserve the raw two-byte year.
    pub fn year(&self) -> u16 {
        u16::from_be_bytes([self.bytes[0], self.bytes[1]])
    }
    /// Preserve the raw month, including zero or unsupported values.
    pub fn month(&self) -> u8 {
        self.bytes[2]
    }
    /// Preserve the raw day.
    pub fn day(&self) -> u8 {
        self.bytes[3]
    }
    /// Preserve the raw hour.
    pub fn hour(&self) -> u8 {
        self.bytes[4]
    }
    /// Preserve the raw minute.
    pub fn minute(&self) -> u8 {
        self.bytes[5]
    }
    /// Preserve the raw second.
    pub fn second(&self) -> u8 {
        self.bytes[6]
    }
}
impl fmt::Debug for RawDate<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RawDate { redacted }")
    }
}
impl fmt::Display for RawDate<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RawDate { redacted }")
    }
}

#[derive(Default)]
struct AttributeFields {
    version: Option<u32>,
    server_level: Option<u16>,
    password_level: Option<u8>,
    mfa: Option<bool>,
    seed: Option<Range<usize>>,
    job: Option<Range<usize>>,
}
#[derive(Default)]
struct SignonFields {
    server_ccsid: Option<u32>,
    user: Option<Range<usize>>,
    date_1106: Option<Range<usize>>,
    date_1107: Option<Range<usize>>,
    date_1108: Option<Range<usize>>,
    warning: Option<i32>,
    job: Option<Range<usize>>,
}
#[derive(Default)]
struct StartFields {
    user: Option<Range<usize>>,
    job: Option<Range<usize>>,
}
pub struct AttributesReply {
    core: Core,
    fields: AttributeFields,
}
pub struct SeedExchangeReply {
    core: Core,
    mfa: Option<bool>,
}
pub struct SignonReply {
    core: Core,
    fields: SignonFields,
}
pub struct StartServiceReply {
    core: Core,
    fields: StartFields,
}

macro_rules! common {
    ($($name:ident),+ $(,)?)=>{$(
        impl $name {
            /// Borrow-safe numeric header metadata; no capability inference is performed.
            pub fn header(&self)->Header { self.core.header }
            /// Return the decoded host RC classification.
            pub fn status(&self)->ReplyStatus { self.core.status }
            /// Include every LL/CP entry, including unknown entries.
            pub fn parameter_count(&self)->usize { self.core.parameter_count }
            /// Return the verified number of diagnostic messages.
            pub fn diagnostic_count(&self)->usize { self.core.diagnostics.len() }
            /// Borrow checked diagnostics from the single retained frame.
            pub fn diagnostics(&self)->Diagnostics<'_> { Diagnostics::new(self.core.raw.expose(),&self.core.diagnostics) }
            /// Borrow unknown parameters in original order, without deduplication.
            pub fn unknown_parameters(&self)->UnknownParameters<'_> { UnknownParameters{parameters:self.core.parameters(),kind:self.core.kind} }
        }
        impl fmt::Debug for $name {
            fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result { f.write_str(concat!(stringify!($name)," { redacted }")) }
        }
        impl fmt::Display for $name {
            fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result { f.write_str(concat!(stringify!($name)," { redacted }")) }
        }
    )+};
}
common!(
    AttributesReply,
    SeedExchangeReply,
    SignonReply,
    StartServiceReply
);

#[cfg(feature = "client")]
impl StartServiceReply {
    /// A consuming SQL owner accounts inherited storage without copying authentication metadata.
    pub(crate) fn retained_capacity(&self) -> Option<usize> {
        self.core.raw.capacity().checked_add(
            self.core
                .diagnostics
                .capacity()
                .checked_mul(std::mem::size_of::<Descriptor>())?,
        )
    }
}

impl AttributesReply {
    /// Return the declared version or absence on host failure.
    pub fn version(&self) -> Option<u32> {
        self.fields.version
    }
    /// Return the declared server level without defaulting a missing value.
    pub fn server_level(&self) -> Option<u16> {
        self.fields.server_level
    }
    /// Unknown levels remain raw; PasswordLevel::try_from is the explicit admission boundary.
    pub fn password_level(&self) -> Option<u8> {
        self.fields.password_level
    }
    /// Preserve absence independently from explicit false.
    pub fn mfa(&self) -> Option<bool> {
        self.fields.mfa
    }
    /// Explicitly borrow an optional, validated eight-byte seed.
    pub fn expose_seed(&self) -> Option<&[u8; 8]> {
        self.fields.seed.as_ref().map(|range| {
            self.core
                .data(range)
                .try_into()
                .expect("validated seed width")
        })
    }
    /// Borrow the optional job identifier with its own CCSID.
    pub fn job(&self) -> Option<EncodedText<'_>> {
        self.fields.job.as_ref().map(|r| self.core.text(r))
    }
}
impl SeedExchangeReply {
    /// A host-failure reply may omit the seed entirely.
    pub fn expose_seed(&self) -> Option<&[u8; 8]> {
        if self.core.header.template_length() == 12 {
            Some(
                self.core.raw.expose()[24..32]
                    .try_into()
                    .expect("validated seed template"),
            )
        } else {
            None
        }
    }
    /// Preserve optional MFA metadata without inferring support from header attributes.
    pub fn mfa(&self) -> Option<bool> {
        self.mfa
    }
}
impl SignonReply {
    /// Return the explicit server CCSID, including zero.
    pub fn server_ccsid(&self) -> Option<u32> {
        self.fields.server_ccsid
    }
    /// Borrow the user bytes with their field CCSID.
    pub fn user(&self) -> Option<EncodedText<'_>> {
        self.fields.user.as_ref().map(|r| self.core.text(r))
    }
    /// Borrow the job bytes with their field CCSID.
    pub fn job(&self) -> Option<EncodedText<'_>> {
        self.fields.job.as_ref().map(|r| self.core.text(r))
    }
    /// Preserve the signed warning value rather than reinterpreting its meaning.
    pub fn warning(&self) -> Option<i32> {
        self.fields.warning
    }
    /// Borrow the complete raw date payload (at least seven bytes) carried by CP1106.
    pub fn date_1106(&self) -> Option<RawDate<'_>> {
        self.fields.date_1106.as_ref().map(|r| RawDate {
            bytes: self.core.data(r),
        })
    }
    /// Borrow the complete raw date payload (at least seven bytes) carried by CP1107.
    pub fn date_1107(&self) -> Option<RawDate<'_>> {
        self.fields.date_1107.as_ref().map(|r| RawDate {
            bytes: self.core.data(r),
        })
    }
    /// Borrow the complete raw date payload (at least seven bytes) carried by CP1108.
    pub fn date_1108(&self) -> Option<RawDate<'_>> {
        self.fields.date_1108.as_ref().map(|r| RawDate {
            bytes: self.core.data(r),
        })
    }
}
impl StartServiceReply {
    /// Borrow the user identifier without trimming or decoding it.
    pub fn user(&self) -> Option<EncodedText<'_>> {
        self.fields.user.as_ref().map(|r| self.core.text(r))
    }
    /// Borrow the job identifier without trimming or decoding it.
    pub fn job(&self) -> Option<EncodedText<'_>> {
        self.fields.job.as_ref().map(|r| self.core.text(r))
    }
}

fn invalid() -> Error {
    Error::new(ErrorKind::InvalidField)
}
fn width(data: &[u8], expected: usize) -> Result<(), Error> {
    if data.len() == expected {
        Ok(())
    } else {
        Err(invalid())
    }
}
fn claim(seen: &mut u16, bit: u16) -> Result<(), Error> {
    if *seen & bit != 0 {
        return Err(Error::new(ErrorKind::DuplicateParameter));
    }
    *seen |= bit;
    Ok(())
}
fn range(parameter: Parameter<'_>) -> Result<Range<usize>, Error> {
    let start = parameter.data_offset();
    let end = start
        .checked_add(parameter.expose_data().len())
        .ok_or(Error::new(ErrorKind::InvalidLength))?;
    Ok(start..end)
}
fn encoded_text(parameter: Parameter<'_>, user: bool) -> Result<Range<usize>, Error> {
    let length = parameter.expose_data().len();
    if length < 4 || (user && length > 14) {
        return Err(invalid());
    }
    range(parameter)
}
fn mfa(data: &[u8]) -> Result<bool, Error> {
    width(data, 1)?;
    match data[0] {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(invalid()),
    }
}

fn attributes(view: &FrameView<'_>, status: ReplyStatus) -> Result<AttributeFields, Error> {
    let mut fields = AttributeFields::default();
    let mut seen = 0;
    for p in view.parameters()? {
        let data = p.expose_data();
        match p.code_point() {
            0x1101 => {
                claim(&mut seen, 1)?;
                width(data, 4)?;
                fields.version = Some(u32::from_be_bytes(data.try_into().unwrap()));
            }
            0x1102 => {
                claim(&mut seen, 2)?;
                width(data, 2)?;
                fields.server_level = Some(u16::from_be_bytes(data.try_into().unwrap()));
            }
            0x1103 => {
                claim(&mut seen, 4)?;
                width(data, 8)?;
                fields.seed = Some(range(p)?);
            }
            0x1119 => {
                claim(&mut seen, 8)?;
                width(data, 1)?;
                fields.password_level = Some(data[0]);
            }
            0x112e => {
                claim(&mut seen, 16)?;
                fields.mfa = Some(mfa(data)?);
            }
            0x111f => {
                claim(&mut seen, 32)?;
                fields.job = Some(encoded_text(p, false)?);
            }
            _ => {}
        }
    }
    if status == ReplyStatus::Success && (fields.version.is_none() || fields.server_level.is_none())
    {
        return Err(Error::new(ErrorKind::MissingParameter));
    }
    Ok(fields)
}
fn seed_fields(view: &FrameView<'_>, _: ReplyStatus) -> Result<Option<bool>, Error> {
    let mut value = None;
    for p in view.parameters()? {
        if p.code_point() == 0x112e {
            if value.is_some() {
                return Err(Error::new(ErrorKind::DuplicateParameter));
            }
            value = Some(mfa(p.expose_data())?);
        }
    }
    Ok(value)
}
/// Source reads a seven-byte prefix without constraining the tail; preserve the entire owner range (20261116-native-hostserver-client F12/D35).
fn date_range(parameter: Parameter<'_>) -> Result<Range<usize>, Error> {
    if parameter.expose_data().len() < 7 {
        return Err(Error::new(ErrorKind::InvalidField));
    }
    range(parameter)
}
fn signon(view: &FrameView<'_>, _: ReplyStatus) -> Result<SignonFields, Error> {
    let mut fields = SignonFields::default();
    let mut seen = 0;
    for p in view.parameters()? {
        let data = p.expose_data();
        match p.code_point() {
            0x1114 => {
                claim(&mut seen, 1)?;
                width(data, 4)?;
                fields.server_ccsid = Some(u32::from_be_bytes(data.try_into().unwrap()));
            }
            0x1104 => {
                claim(&mut seen, 2)?;
                fields.user = Some(encoded_text(p, true)?);
            }
            0x1106 => {
                claim(&mut seen, 4)?;
                fields.date_1106 = Some(date_range(p)?);
            }
            0x1107 => {
                claim(&mut seen, 8)?;
                fields.date_1107 = Some(date_range(p)?);
            }
            0x1108 => {
                claim(&mut seen, 16)?;
                fields.date_1108 = Some(date_range(p)?);
            }
            0x112c => {
                claim(&mut seen, 32)?;
                width(data, 4)?;
                fields.warning = Some(i32::from_be_bytes(data.try_into().unwrap()));
            }
            0x111f => {
                claim(&mut seen, 64)?;
                fields.job = Some(encoded_text(p, false)?);
            }
            _ => {}
        }
    }
    Ok(fields)
}
fn start(view: &FrameView<'_>, _: ReplyStatus) -> Result<StartFields, Error> {
    let mut fields = StartFields::default();
    let mut seen = 0;
    for p in view.parameters()? {
        match p.code_point() {
            0x1104 => {
                claim(&mut seen, 1)?;
                fields.user = Some(encoded_text(p, true)?);
            }
            0x111f => {
                claim(&mut seen, 2)?;
                fields.job = Some(encoded_text(p, false)?);
            }
            _ => {}
        }
    }
    Ok(fields)
}

fn decode<T>(
    raw: SecretBytes,
    server: u16,
    reply: u16,
    correlation: u32,
    kind: Kind,
    limits: WireLimits,
    fields: impl FnOnce(&FrameView<'_>, ReplyStatus) -> Result<T, Error>,
) -> Result<(Core, T), Error> {
    let view = FrameView::parse_exact(raw.expose(), limits)?;
    let header = view.header();
    if header.server_id() != server
        || header.request_id() != reply
        || header.correlation() != correlation
    {
        return Err(Error::new(ErrorKind::UnexpectedReply));
    }
    let template = view.expose_template();
    let allowed = match kind {
        Kind::Seed => matches!(template.len(), 4 | 12),
        _ => template.len() == 4,
    };
    if !allowed {
        return Err(Error::new(ErrorKind::InvalidLength));
    }
    let rc = u32::from_be_bytes(template[..4].try_into().unwrap());
    let status = if rc == 0 {
        ReplyStatus::Success
    } else {
        ReplyStatus::HostFailure(rc)
    };
    if matches!(kind, Kind::Seed) && status == ReplyStatus::Success && template.len() != 12 {
        return Err(Error::new(ErrorKind::InvalidLength));
    }
    let parameter_count = view.parameters()?.len();
    let fields = fields(&view, status)?;
    let diagnostics = diagnostic::decode(&view, limits)?;
    Ok((
        Core {
            raw,
            header,
            limits,
            kind,
            status,
            parameter_count,
            diagnostics,
        },
        fields,
    ))
}

/// Consume and validate a sign-on attributes reply, retaining missing optional metadata as None.
pub fn decode_attributes(
    raw: SecretBytes,
    correlation: u32,
    limits: WireLimits,
) -> Result<AttributesReply, Error> {
    let (core, fields) = decode(
        raw,
        0xe009,
        0xf003,
        correlation,
        Kind::Attributes,
        limits,
        attributes,
    )?;
    Ok(AttributesReply { core, fields })
}
/// Consume a seed reply for the explicitly expected service and correlation.
pub fn decode_seed_exchange(
    raw: SecretBytes,
    service: Service,
    correlation: u32,
    limits: WireLimits,
) -> Result<SeedExchangeReply, Error> {
    let (core, mfa) = decode(
        raw,
        service.server_id(),
        0xf001,
        correlation,
        Kind::Seed,
        limits,
        seed_fields,
    )?;
    Ok(SeedExchangeReply { core, mfa })
}
/// Consume a sign-on reply without treating a nonzero host RC as local parse failure.
pub fn decode_signon(
    raw: SecretBytes,
    correlation: u32,
    limits: WireLimits,
) -> Result<SignonReply, Error> {
    let (core, fields) = decode(
        raw,
        0xe009,
        0xf004,
        correlation,
        Kind::Signon,
        limits,
        signon,
    )?;
    Ok(SignonReply { core, fields })
}
/// Consume a start reply only for the expected service, response identifier, and correlation.
pub fn decode_start_service(
    raw: SecretBytes,
    service: Service,
    correlation: u32,
    limits: WireLimits,
) -> Result<StartServiceReply, Error> {
    let (core, fields) = decode(
        raw,
        service.server_id(),
        0xf002,
        correlation,
        Kind::Start,
        limits,
        start,
    )?;
    Ok(StartServiceReply { core, fields })
}
