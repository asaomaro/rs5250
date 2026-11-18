//! SQL attribute facts: ACS DBSQLAttributesDS/DBReplyServerAttributes and
//! AS400JDBCConnectionImpl::setServerAttributes; native-hostserver-database F8/F11/F38/F47.
//! Request declarations are not evidence that a server accepted a capability. Replies retain
//! every CP in wire order; no last-wins lookup can silently discard contradictory attributes.
use super::{
    error::{DatabaseErrorKind as Kind, Result},
    limits::{OperationWork, Resource, RetainedLedger, RetentionLease},
    wire::{OwnedRequest, ReplyEnvelope, RequestFields, RequestPlan},
};
use std::{
    fmt,
    mem::{size_of, size_of_val},
};
use ts5250_ebcdic::strict::{StrictCodec, StrictError};
use zeroize::Zeroizing;

const MAX_ATTRIBUTES: usize = 16;
const ATTRIBUTE_BYTES: usize = 20;
const SERVER_ATTRIBUTES: u16 = 0x3804;

/// Pure wire target, without session identity or authority to use a remote resource.
#[derive(Clone, Copy, Default)]
pub struct AttributeTarget {
    pub instance: u32,
    pub rpb: u16,
}

/// Explicit metadata format declaration; Original is not an implicit fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtendedFormats {
    Extended,
    SuperExtended,
}

/// The RLE declaration uses the same scalar option as None; reply decoding still needs the
/// separately selected mode. Old compression has no native variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompressionMode {
    None,
    Rle,
}

/// Native transaction vocabulary maps explicitly to the SQL attribute parser's numbering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitmentControl {
    None,
    ReadUncommitted,
    ReadCommitted,
    RepeatableRead,
    Serializable,
}

impl CommitmentControl {
    /// The parser's wire numbering also applies to the confirmed attributes reply.
    pub(crate) const fn parser_value(self) -> i16 {
        match self {
            Self::None => 0,
            Self::ReadUncommitted => 2,
            Self::ReadCommitted => 1,
            Self::RepeatableRead => 3,
            Self::Serializable => 4,
        }
    }
}

/// Exact decimal parser dimensions, validated before request encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecimalLimits {
    precision: u16,
    scale: u16,
    divide_scale: u16,
}
impl DecimalLimits {
    /// Keep all dimensions explicit; no clamping or automatic precision promotion occurs.
    pub fn new(precision: u16, scale: u16, divide_scale: u16) -> Result<Self> {
        // Native supported dimensions are bounded independently; divide scale is not inferred from scale.
        if precision == 0 || precision > 63 || scale > precision || divide_scale > 63 {
            return Err(Kind::InvalidInput.into());
        }
        Ok(Self {
            precision,
            scale,
            divide_scale,
        })
    }
}

/// Caller-supplied canonical RDB name. A fixed erased owner avoids a detached plaintext String.
pub struct RelationalDatabaseName {
    encoded: Zeroizing<[u8; 18]>,
}
impl RelationalDatabaseName {
    /// Accept 1..18 printable uppercase ASCII bytes, rejecting lossy case conversion or truncation.
    pub fn new(name: &str) -> Result<Self> {
        if name.is_empty()
            || name.len() > 18
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_graphic() && !byte.is_ascii_lowercase())
        {
            return Err(Kind::InvalidInput.into());
        }
        let mut encoded = Zeroizing::new([0x40; 18]);
        let written = codec(37)?
            .encode_into(name, &mut encoded[..])
            .map_err(text_error)?;
        if written != name.len() {
            return Err(Kind::InvalidLength.into());
        }
        Ok(Self { encoded })
    }

    /// Copy the fixed field inside the private lease that will configure a separate SQL control connection.
    #[cfg(feature = "client")]
    pub(crate) fn copy_for_control(&self) -> Self {
        Self {
            encoded: Zeroizing::new(*self.encoded),
        }
    }
}
impl fmt::Debug for RelationalDatabaseName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RelationalDatabaseName { redacted }")
    }
}
/// Only implemented native capabilities are advertised; there is no raw capability-mask input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientSupport {
    true_auto: bool,
    long_column: bool,
    long_schema: bool,
    multiple_sqlca: bool,
    boolean: bool,
}
impl ClientSupport {
    /// Derive the supported subset from the confirmed server version gates, without ROWID support.
    pub fn for_version(version: Vrm) -> Self {
        let version = (version.version, version.release, version.modification);
        Self {
            true_auto: version > (5, 2, 0),
            long_column: version >= (5, 4, 0),
            long_schema: version >= (7, 1, 0),
            multiple_sqlca: version >= (7, 1, 0),
            boolean: version > (7, 4, 0),
        }
    }
    /// Inspect support for mandatory true auto-commit.
    pub const fn true_auto_commit(self) -> bool {
        self.true_auto
    }
    /// Inspect the declared long-column-name capability.
    pub const fn long_column_names(self) -> bool {
        self.long_column
    }
    /// Inspect the declared long-schema-name capability.
    pub const fn long_schema_names(self) -> bool {
        self.long_schema
    }
    /// Inspect the declared ordered multiple-SQLCA capability.
    pub const fn multiple_sqlca(self) -> bool {
        self.multiple_sqlca
    }
    /// Inspect the declared native Boolean capability.
    pub const fn boolean(self) -> bool {
        self.boolean
    }
    /// One emitter keeps the single true-auto declaration and native subset on identical wire bits.
    fn wire_bits(self) -> u32 {
        (u32::from(self.true_auto) * 0x4000_0000)
            | (u32::from(self.long_column) * 0x2000_0000)
            | (u32::from(self.long_schema) * 0x1000_0000)
            | (u32::from(self.multiple_sqlca) * 0x0200_0000)
            | (u32::from(self.boolean) * 0x0400_0000)
    }
}
pub(crate) const MAX_LOB_THRESHOLD: u32 = 0xF0_0000;

/// Native supported attribute subset. ISO formats and true auto-commit support are explicit
/// declarations, not a copy of unrelated Source capability bits or a compatibility profile.
#[derive(Clone, Copy)]
pub enum Attribute<'a> {
    ClientCcsid(u16),
    RelationalDatabaseName(&'a RelationalDatabaseName),
    ClientSupport(ClientSupport),
    ClientFunctionalLevel(&'a str),
    IsoDate,
    IsoTime,
    CommitmentControl(CommitmentControl),
    ExtendedFormats(ExtendedFormats),
    LobThreshold(u32),
    Compression(CompressionMode),
    AutoCommit(bool),
    TrueAutoCommitSupport(bool),
    DecimalLimits(DecimalLimits),
    InputLocatorsNotHeld,
    PersistentLocators,
}

/// Borrowed attribute plan. It retains no copied payload or encoded scratch; every operation
/// creates bounded erased stack scratch, and only the shared OwnedRequest retains payload storage.
pub struct AttributeRequest<'a> {
    fields: RequestFields,
    settings: &'a [Attribute<'a>],
}
impl<'a> AttributeRequest<'a> {
    /// Request server attributes without setting any property or inventing an open-session ack.
    pub fn retrieve(target: AttributeTarget, work: &mut OperationWork<'_>) -> Result<Self> {
        let request = Self::new(target, 0x1F81, &[]);
        request.encoded_len(work)?;
        Ok(request)
    }
    /// Validate the supported settings and reject duplicate setters before exposing a plan.
    pub fn set(
        target: AttributeTarget,
        settings: &'a [Attribute<'a>],
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        if settings.len() > MAX_ATTRIBUTES {
            return Err(Kind::Limit.into());
        }
        work.limits()
            .check(Resource::LogicalCodepoints, settings.len())?;
        let request = Self::new(target, 0x1F80, settings);
        request.encoded_len(work)?;
        Ok(request)
    }
    /// Inspect the complete uncompressed request length under the current operation budget.
    pub fn encoded_len(&self, work: &mut OperationWork<'_>) -> Result<usize> {
        self.with_plan(work, |plan, work| plan.encoded_len(work))
    }
    /// Validate every setting and output span before the common writer changes caller storage.
    pub fn encode_into(&self, out: &mut [u8], work: &mut OperationWork<'_>) -> Result<usize> {
        self.with_plan(work, |plan, work| plan.encode_into(out, work))
    }
    /// Admit the shared secret request owner before allocation and encoding.
    pub fn encode_owned(
        &self,
        ledger: &RetainedLedger,
        work: &mut OperationWork<'_>,
    ) -> Result<OwnedRequest> {
        self.with_plan(work, |plan, work| plan.encode_owned(ledger, work))
    }
    /// Borrow caller settings only; callers run the shared preflight before returning this plan.
    fn new(target: AttributeTarget, function_id: u16, settings: &'a [Attribute<'a>]) -> Self {
        Self {
            fields: RequestFields {
                instance: target.instance,
                function_id,
                bitmap: 0x8100_0000,
                rpb: target.rpb,
                ..RequestFields::default()
            },
            settings,
        }
    }
    /// Borrow fixed CP scratch only during the shared writer call; no detached plan or heap copy.
    fn with_plan<T>(
        &self,
        work: &mut OperationWork<'_>,
        emit: impl FnOnce(RequestPlan<'_>, &mut OperationWork<'_>) -> Result<T>,
    ) -> Result<T> {
        let scratch_bytes = MAX_ATTRIBUTES
            .checked_mul(ATTRIBUTE_BYTES)
            .and_then(|bytes| bytes.checked_add(size_of::<[(u16, &[u8]); MAX_ATTRIBUTES]>()))
            .ok_or(Kind::Overflow)?;
        charge(work, scratch_bytes)?;
        let mut payload = Zeroizing::new([[0u8; ATTRIBUTE_BYTES]; MAX_ATTRIBUTES]);
        let mut codes = [0u16; MAX_ATTRIBUTES];
        let mut lengths = [0usize; MAX_ATTRIBUTES];
        charge(
            work,
            size_of_val(&codes)
                .checked_add(size_of_val(&lengths))
                .ok_or(Kind::Overflow)?,
        )?;
        for (index, setting) in self.settings.iter().enumerate() {
            let (code, length) = encode_attribute(*setting, &mut payload[index], work)?;
            if codes[..index].contains(&code) {
                return Err(Kind::InvalidInput.into());
            }
            codes[index] = code;
            lengths[index] = length;
        }
        let mut parameters: [(u16, &[u8]); MAX_ATTRIBUTES] = [(0, &[]); MAX_ATTRIBUTES];
        for (index, slot) in parameters[..self.settings.len()].iter_mut().enumerate() {
            *slot = (codes[index], &payload[index][..lengths[index]]);
        }
        let plan = RequestPlan::new(self.fields, &parameters[..self.settings.len()], work)?;
        emit(plan, work)
    }
}

/// Encode one bounded setter after checking its semantic domain; byte meanings stay operation-local.
fn encode_attribute(
    setting: Attribute<'_>,
    out: &mut [u8; ATTRIBUTE_BYTES],
    work: &mut OperationWork<'_>,
) -> Result<(u16, usize)> {
    charge(work, ATTRIBUTE_BYTES)?;
    let (code, length) = match setting {
        Attribute::ClientCcsid(ccsid) => {
            codec(ccsid)?;
            out[..2].copy_from_slice(&ccsid.to_be_bytes());
            (0x3801, 2)
        }
        Attribute::ClientFunctionalLevel(level) => {
            let bytes = level.as_bytes();
            validate_functional(bytes, true)?;
            let converter = codec(37)?;
            charge(work, bytes.len().checked_mul(3).ok_or(Kind::Overflow)?)?;
            out[..2].copy_from_slice(&37u16.to_be_bytes());
            let length = converter
                .encode_into(level, &mut out[2..12])
                .map_err(text_error)?;
            if length != 10 {
                return Err(Kind::InvalidLength.into());
            }
            (0x3803, 14)
        }
        Attribute::IsoDate => {
            out[..2].copy_from_slice(&5u16.to_be_bytes());
            (0x3807, 2)
        }
        Attribute::IsoTime => {
            out[..2].copy_from_slice(&2u16.to_be_bytes());
            (0x3809, 2)
        }
        Attribute::CommitmentControl(value) => {
            out[..2].copy_from_slice(&value.parser_value().to_be_bytes());
            (0x380E, 2)
        }
        Attribute::ExtendedFormats(value) => {
            out[0] = match value {
                ExtendedFormats::Extended => 0xF1,
                ExtendedFormats::SuperExtended => 0xF2,
            };
            (0x3821, 1)
        }
        Attribute::LobThreshold(value) => {
            if value > MAX_LOB_THRESHOLD {
                return Err(Kind::InvalidInput.into());
            }
            out[..4].copy_from_slice(&value.to_be_bytes());
            (0x3822, 4)
        }
        Attribute::Compression(_) => {
            out[..2].copy_from_slice(&0u16.to_be_bytes());
            (0x3823, 2)
        }
        Attribute::AutoCommit(value) => {
            out[0] = if value { 0xE8 } else { 0xD5 };
            (0x3824, 1)
        }
        Attribute::RelationalDatabaseName(name) => {
            out[..2].copy_from_slice(&37u16.to_be_bytes());
            out[2..20].copy_from_slice(&name.encoded[..]);
            (0x3826, 20)
        }
        Attribute::ClientSupport(value) => {
            out[..4].copy_from_slice(&value.wire_bits().to_be_bytes());
            (0x3825, 4)
        }
        Attribute::TrueAutoCommitSupport(value) => {
            let support = ClientSupport {
                true_auto: value,
                long_column: false,
                long_schema: false,
                multiple_sqlca: false,
                boolean: false,
            };
            out[..4].copy_from_slice(&support.wire_bits().to_be_bytes());
            (0x3825, 4)
        }
        Attribute::DecimalLimits(value) => {
            out[..2].copy_from_slice(&value.precision.to_be_bytes());
            out[2..4].copy_from_slice(&value.scale.to_be_bytes());
            out[4..6].copy_from_slice(&value.divide_scale.to_be_bytes());
            (0x3827, 6)
        }
        Attribute::InputLocatorsNotHeld => {
            out[0] = 0xD5;
            (0x3829, 1)
        }
        Attribute::PersistentLocators => {
            out[..2].copy_from_slice(&1u16.to_be_bytes());
            (0x3830, 2)
        }
    };
    Ok((code, length))
}

/// Parse the fixed textual functional declaration rather than accepting arbitrary low nibbles.
fn validate_functional(bytes: &[u8], request_padding: bool) -> Result<(Vrm, u16)> {
    if bytes.len() != 10
        || bytes[0] != b'V'
        || bytes[2] != b'R'
        || bytes[4] != b'M'
        || ![bytes[1], bytes[3], bytes[5]]
            .iter()
            .all(u8::is_ascii_digit)
    {
        return Err(Kind::InvalidValue.into());
    }
    let suffix = &bytes[6..];
    let digits = suffix
        .iter()
        .position(|&byte| byte == b' ')
        .unwrap_or(suffix.len());
    let tail = &suffix[..digits];
    if tail.is_empty()
        || !tail.iter().all(u8::is_ascii_digit)
        || !suffix[digits..].iter().all(|&byte| byte == b' ')
        || (!request_padding && digits != suffix.len())
    {
        return Err(Kind::InvalidValue.into());
    }
    let mut level = 0u16;
    for digit in tail {
        level = level
            .checked_mul(10)
            .and_then(|n| n.checked_add(u16::from(digit - b'0')))
            .ok_or(Kind::Overflow)?;
    }
    Ok((
        Vrm {
            version: bytes[1] - b'0',
            release: bytes[3] - b'0',
            modification: bytes[5] - b'0',
        },
        level,
    ))
}

/// SQL attribute VRM has textual positions; sign-on's packed32 layout is unrelated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vrm {
    pub version: u8,
    pub release: u8,
    pub modification: u8,
}

struct ServerRecord {
    parameter_index: usize,
    parser_options: [i16; 9],
    translation: u8,
    ccsid: u16,
    nls: i16,
    vrm: Vrm,
    functional_level: u16,
    schema_length: usize,
}

/// Attribute interpretation retains the complete envelope and one bounded metadata index per
/// server record. Unknown CPs, duplicates, opaque prefixes and tails stay available explicitly.
/// ```compile_fail
/// use ts5250_hostserver::database::attributes::AttributeReply;
/// fn duplicate(reply: &AttributeReply) -> AttributeReply { reply.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::attributes::AttributeReply;
/// fn serialize(reply: &AttributeReply) { let _ = serde_json::to_string(reply); }
/// ```
pub struct AttributeReply {
    envelope: ReplyEnvelope,
    records: Vec<ServerRecord>,
    lease: RetentionLease,
}
impl AttributeReply {
    /// Consume an already structurally validated envelope. Host class/RC remains independent;
    /// a well-formed attributes CP does not turn an error response into an acknowledged setting.
    pub fn parse(envelope: ReplyEnvelope, work: &mut OperationWork<'_>) -> Result<Self> {
        envelope.check_current_limits(work)?;
        charge(work, envelope.parameter_count())?;
        let count = envelope
            .parameters()
            .filter(|cp| cp.code_point() == SERVER_ATTRIBUTES)
            .count();
        work.limits().check(Resource::MetadataFields, count)?;
        let requested_index = count
            .checked_mul(size_of::<ServerRecord>())
            .ok_or(Kind::Overflow)?;
        let requested = size_of::<Self>()
            .checked_add(requested_index)
            .ok_or(Kind::Overflow)?;
        let mut lease = envelope.raw().ledger().lease(requested, 1)?;
        charge(work, requested)?;
        let mut records = Vec::new();
        records
            .try_reserve_exact(count)
            .map_err(|_| Kind::Allocation)?;
        work.limits()
            .check(Resource::MetadataFields, records.capacity())?;
        let actual = records
            .capacity()
            .checked_mul(size_of::<ServerRecord>())
            .ok_or(Kind::Overflow)?;
        let extra = actual.checked_sub(requested_index).ok_or(Kind::Internal)?;
        lease.grow(extra)?;
        charge(work, extra)?;
        charge(work, envelope.parameter_count())?;
        for (index, cp) in envelope.parameters().enumerate() {
            if cp.code_point() == SERVER_ATTRIBUTES {
                records.push(parse_server_record(index, cp.expose(), work)?);
            }
        }
        Ok(Self {
            envelope,
            records,
            lease,
        })
    }
    /// Borrow all original parameters, class/RC and template bytes, including unknown entries.
    pub fn envelope(&self) -> &ReplyEnvelope {
        &self.envelope
    }
    /// Count actual server-attribute records; zero is retained as missing data, never fabricated.
    pub fn record_count(&self) -> usize {
        self.records.len()
    }
    /// Borrow a particular wire-ordered server record rather than selecting the last duplicate.
    pub fn record(&self, index: usize) -> Option<ServerAttributesRef<'_>> {
        self.records.get(index).map(|record| ServerAttributesRef {
            record,
            payload: self
                .envelope
                .parameter(record.parameter_index)
                .expect("validated attribute index")
                .expose(),
        })
    }
    /// Inspect this owner's inline/actual-index charge separately from the nested envelope.
    pub fn metadata_charge(&self) -> u64 {
        self.lease.charged_bytes()
    }
}

/// Borrowed textual/raw fields remain tied to the charged reply. Conversion CCSID is explicit;
/// no string allocation, trimming of names, or formatting of a host job identifier occurs here.
/// ```compile_fail
/// use ts5250_hostserver::database::attributes::AttributeReply;
/// fn detached(reply: AttributeReply) -> &'static [u8] { reply.record(0).unwrap().job_identifier() }
/// ```
pub struct ServerAttributesRef<'a> {
    record: &'a ServerRecord,
    payload: &'a [u8],
}
impl<'a> ServerAttributesRef<'a> {
    /// Preserve the full CP payload, including its opaque two-byte prefix and unknown tail.
    pub fn raw(&self) -> &'a [u8] {
        self.payload
    }
    /// Borrow the prefix without asserting that it is a CCSID or another known field.
    pub fn prefix_opaque(&self) -> &'a [u8] {
        &self.payload[..2]
    }
    /// Expose signed parser options in their fixed wire order, without narrowing or enum coercion.
    pub fn parser_options(&self) -> [i16; 9] {
        self.record.parser_options
    }
    /// Inspect the unchanged translation flag byte.
    pub fn translation_indicator(&self) -> u8 {
        self.record.translation
    }
    /// Server text conversion is separate from the requested client SQL text CCSID.
    pub fn server_ccsid(&self) -> u16 {
        self.record.ccsid
    }
    /// Inspect the signed native NLS value, without substituting an unknown value.
    pub fn nls_value(&self) -> i16 {
        self.record.nls
    }
    /// Read the strictly decoded VRM components from their SQL textual positions.
    pub fn vrm(&self) -> Vrm {
        self.record.vrm
    }
    /// Inspect the checked decimal functional suffix; malformed text never becomes zero.
    pub fn functional_level(&self) -> u16 {
        self.record.functional_level
    }
    /// This Source capability gate is independent of VRM and does not promise cancel effect.
    pub fn has_cancel_job_identifier(&self) -> bool {
        self.record.functional_level >= 5
    }
    /// Explicitly borrow all ten encoded functional bytes with their original padding.
    pub fn functional_level_raw(&self) -> &'a [u8] {
        &self.payload[52..62]
    }
    /// Borrow encoded RDB text without trimming it or exposing it in diagnostics.
    pub fn relational_database_name(&self) -> &'a [u8] {
        &self.payload[62..80]
    }
    /// Borrow the fixed default-library field, keeping its original padding.
    pub fn default_library_name(&self) -> &'a [u8] {
        &self.payload[80..90]
    }
    /// Borrow the opaque encoded job field; this is not a public remote-operation token.
    pub fn job_identifier(&self) -> &'a [u8] {
        &self.payload[90..116]
    }
    /// Borrow the declared variable schema; signed length and its complete span were checked.
    pub fn default_schema_name(&self) -> &'a [u8] {
        &self.payload[118..118 + self.record.schema_length]
    }
    /// Preserve all unknown bytes after the declared supported schema region.
    pub fn unknown_tail(&self) -> &'a [u8] {
        &self.payload[118 + self.record.schema_length..]
    }
}

/// Validate every supported field span before strict conversion or indexing. The supported native
/// shape includes schema length; older short layouts remain explicitly unconfirmed/unsupported.
fn parse_server_record(
    parameter_index: usize,
    payload: &[u8],
    work: &mut OperationWork<'_>,
) -> Result<ServerRecord> {
    charge(
        work,
        payload
            .len()
            .checked_add(size_of::<ServerRecord>())
            .ok_or(Kind::Overflow)?,
    )?;
    let data = payload.get(2..).ok_or(Kind::InvalidLength)?;
    if data.len() < 116 {
        return Err(Kind::InvalidLength.into());
    }
    let schema_signed = i16::from_be_bytes([data[114], data[115]]);
    let schema_length = usize::try_from(schema_signed).map_err(|_| Kind::InvalidLength)?;
    let schema_end = 116usize.checked_add(schema_length).ok_or(Kind::Overflow)?;
    if schema_end > data.len() {
        return Err(Kind::InvalidLength.into());
    }
    let mut parser_options = [0; 9];
    for (index, option) in parser_options.iter_mut().enumerate() {
        *option = i16::from_be_bytes([data[index * 2], data[index * 2 + 1]]);
    }
    let ccsid = u16::from_be_bytes([data[19], data[20]]);
    let converter = codec(ccsid)?;
    // Count plus decode's validation and emit are separate walks; bounded secret scratch erases on drop.
    charge(work, 40 + 3 * 10)?;
    let length = converter.decoded_len(&data[50..60]).map_err(text_error)?;
    if length != 10 {
        return Err(Kind::InvalidValue.into());
    }
    let mut text = Zeroizing::new([0u8; 40]);
    let written = converter
        .decode_into(&data[50..60], &mut text[..])
        .map_err(text_error)?;
    if written != length {
        return Err(Kind::Internal.into());
    }
    // Server suffix is four digits. Request-side right padding must not normalize a malformed reply.
    let (vrm, functional_level) = validate_functional(&text[..written], false)?;
    Ok(ServerRecord {
        parameter_index,
        parser_options,
        translation: data[18],
        ccsid,
        nls: i16::from_be_bytes([data[21], data[22]]),
        vrm,
        functional_level,
        schema_length,
    })
}

/// Select one strict codec without invalid-to-default CCSID fallback.
fn codec(ccsid: u16) -> Result<StrictCodec> {
    StrictCodec::new(u32::from(ccsid)).map_err(text_error)
}
/// Collapse conversion failures to closed local classifications without retaining their input.
fn text_error(error: StrictError) -> super::error::DatabaseError {
    match error {
        StrictError::Unsupported => Kind::UnsupportedCcsid,
        StrictError::InvalidText | StrictError::Unmappable => Kind::InvalidValue,
        StrictError::OutputTooSmall => Kind::InvalidLength,
        StrictError::Overflow => Kind::Overflow,
    }
    .into()
}
/// Native lengths enter the hierarchical operation budget through checked conversion.
fn charge(work: &mut OperationWork<'_>, amount: usize) -> Result<()> {
    work.charge(u64::try_from(amount).map_err(|_| Kind::Overflow)?)
}

macro_rules! redacted { ($($name:ty),*) => { $(
    impl fmt::Debug for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL attributes { redacted }") } }
    impl fmt::Display for $name { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL attributes { redacted }") } }
)* }; }
redacted!(
    AttributeTarget,
    Attribute<'_>,
    AttributeRequest<'_>,
    AttributeReply,
    ServerAttributesRef<'_>
);
