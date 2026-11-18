//! SQL diagnostic layout facts: ACS DBReplySQLCA/DBBaseReplyDS::parse and JDError;
//! 20261117-native-hostserver-database/research.md F49 and
//! 20261117-native-hostserver-database/02-wire-formats/decisions.md D19.
//! The complete envelope retains data alongside diagnostics. Indexes contain no copied text;
//! explicit borrowed conversion alone exposes host strings, and never supplies missing fields.
use super::{
    cell::RawBackingKind,
    error::{DatabaseError, DatabaseErrorKind as Kind, Result},
    limits::{OperationWork, Resource, RetentionLease},
    wire::ReplyEnvelope,
};
use std::{fmt, mem::size_of};
use ts5250_ebcdic::strict::{StrictCodec, StrictError};
use zeroize::Zeroizing;

const SQLCA: u16 = 0x3807;
const FULL_SQLCA: usize = 136;

/// The only confirmed short SQLCA is the empty CP; other short bodies remain uninterpreted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SqlcaShape {
    Empty,
    Full,
    UnsupportedShort,
}

/// Message CP identity is independent of SQLSTATE, host class, or execution success.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageKind {
    Id,
    FirstText,
    SecondText,
}

#[derive(Clone, Copy)]
enum RecordKind {
    Sqlca {
        shape: SqlcaShape,
        errmc_length: usize,
    },
    Message(MessageKind),
}
struct DiagnosticIndex {
    parameter_index: usize,
    kind: RecordKind,
}

/// Ordered, bounded diagnostics retain the entire charged envelope, including main data and
/// duplicate/unknown CPs. Numeric getters never stand in for absent short-form fields.
/// ```compile_fail
/// use ts5250_hostserver::database::diagnostic::DiagnosticReply;
/// fn duplicate(reply: &DiagnosticReply) -> DiagnosticReply { reply.clone() }
/// ```
/// ```compile_fail
/// use ts5250_hostserver::database::diagnostic::DiagnosticReply;
/// fn serialize(reply: &DiagnosticReply) { let _ = serde_json::to_string(reply); }
/// ```
pub struct DiagnosticReply {
    envelope: ReplyEnvelope,
    records: Vec<DiagnosticIndex>,
    server_ccsid: u16,
    lease: RetentionLease,
}
impl DiagnosticReply {
    /// Consume a structurally validated reply and validate every full SQLCA before returning it.
    /// SQLSTATE uses the explicit server converter; messages keep their own declared CCSID.
    pub fn parse(
        envelope: ReplyEnvelope,
        server_ccsid: u16,
        work: &mut OperationWork<'_>,
    ) -> Result<Self> {
        // An envelope may have been admitted under a different operation policy.
        work.limits().check(
            physical_resource(envelope.raw().backing_kind()),
            envelope.raw().len(),
        )?;
        charge(work, envelope.parameter_count())?;
        let count = envelope
            .parameters()
            .filter(|cp| is_diagnostic(cp.code_point()))
            .count();
        work.limits().check(Resource::Diagnostics, count)?;
        let index_bytes = count
            .checked_mul(size_of::<DiagnosticIndex>())
            .ok_or(Kind::Overflow)?;
        let requested = size_of::<Self>()
            .checked_add(index_bytes)
            .ok_or(Kind::Overflow)?;
        let mut lease = envelope.raw().ledger().lease(requested, 1)?;
        charge(work, requested)?;
        let mut records = Vec::new();
        records
            .try_reserve_exact(count)
            .map_err(|_| Kind::Allocation)?;
        work.limits()
            .check(Resource::Diagnostics, records.capacity())?;
        let actual = records
            .capacity()
            .checked_mul(size_of::<DiagnosticIndex>())
            .ok_or(Kind::Overflow)?;
        let extra = actual.checked_sub(index_bytes).ok_or(Kind::Internal)?;
        lease.grow(extra)?;
        charge(work, extra)?;
        charge(work, envelope.parameter_count())?;
        for (parameter_index, cp) in envelope.parameters().enumerate() {
            let kind = match cp.code_point() {
                SQLCA => {
                    let (shape, errmc_length) = validate_sqlca(cp.expose(), server_ccsid, work)?;
                    RecordKind::Sqlca {
                        shape,
                        errmc_length,
                    }
                }
                code @ 0x3801..=0x3803 => {
                    let kind = match code {
                        0x3801 => MessageKind::Id,
                        0x3802 => MessageKind::FirstText,
                        _ => MessageKind::SecondText,
                    };
                    let minimum = if kind == MessageKind::Id { 2 } else { 4 };
                    if !cp.expose().is_empty() && cp.expose().len() < minimum {
                        return Err(Kind::InvalidLength.into());
                    }
                    charge(work, cp.expose().len())?;
                    RecordKind::Message(kind)
                }
                _ => continue,
            };
            records.push(DiagnosticIndex {
                parameter_index,
                kind,
            });
        }
        Ok(Self {
            envelope,
            records,
            server_ccsid,
            lease,
        })
    }
    /// Borrow the complete reply so main data, unknown CPs, and diagnostic order are not lost.
    pub fn envelope(&self) -> &ReplyEnvelope {
        &self.envelope
    }
    /// Inspect host class separately from any SQLCA code or state.
    pub fn error_class(&self) -> u16 {
        self.envelope.error_class()
    }
    /// Inspect the signed32 host return code without truncating it to a command-service code.
    pub fn return_code(&self) -> i32 {
        self.envelope.return_code()
    }
    /// Count every known diagnostic CP, including empty entries and duplicates.
    pub fn record_count(&self) -> usize {
        self.records.len()
    }
    /// Borrow one diagnostic in wire order, without a last-wins map or implicit decoding.
    pub fn record(&self, index: usize) -> Option<DiagnosticRef<'_>> {
        let record = self.records.get(index)?;
        let payload = self
            .envelope
            .parameter(record.parameter_index)
            .expect("validated diagnostic index")
            .expose();
        let backing = self.envelope.raw().backing_kind();
        Some(match record.kind {
            RecordKind::Sqlca {
                shape,
                errmc_length,
            } => DiagnosticRef::Sqlca(SqlcaRef {
                payload,
                shape,
                errmc_length,
                server_ccsid: self.server_ccsid,
                backing,
            }),
            RecordKind::Message(kind) => DiagnosticRef::Message(MessageRef {
                payload,
                kind,
                backing,
            }),
        })
    }
    /// Inspect this owner's inline and actual-capacity metadata charge, excluding its envelope.
    pub fn metadata_charge(&self) -> u64 {
        self.lease.charged_bytes()
    }
}

/// Borrowed diagnostic variants expose no external contents through Debug or Display.
pub enum DiagnosticRef<'a> {
    Sqlca(SqlcaRef<'a>),
    Message(MessageRef<'a>),
}

/// A full SQLCA's field spans were checked at admission; short variants expose raw bytes only.
/// ```compile_fail
/// use ts5250_hostserver::database::diagnostic::{DiagnosticReply, DiagnosticRef};
/// fn detached(reply: DiagnosticReply) -> &'static [u8] {
///     match reply.record(0).unwrap() { DiagnosticRef::Sqlca(ca) => ca.raw(), _ => panic!() }
/// }
/// ```
pub struct SqlcaRef<'a> {
    payload: &'a [u8],
    shape: SqlcaShape,
    errmc_length: usize,
    server_ccsid: u16,
    backing: RawBackingKind,
}
impl<'a> SqlcaRef<'a> {
    /// Inspect supported shape without interpreting an unconfirmed short layout.
    pub fn shape(&self) -> SqlcaShape {
        self.shape
    }
    /// Explicitly borrow every original byte, including opaque fields and extension tails.
    pub fn raw(&self) -> &'a [u8] {
        self.payload
    }
    /// Inspect signed SQLCode only when its complete full-form field exists.
    pub fn sql_code(&self) -> Option<i32> {
        self.full().map(|p| i32_at(p, 12))
    }
    /// Inspect zero-based ERRD1..ERRD6; no absent value is manufactured as zero.
    pub fn errd(&self, index: usize) -> Option<i32> {
        if index >= 6 {
            return None;
        }
        self.full().map(|p| i32_at(p, 96 + index * 4))
    }
    /// Preserve the SQLCABC bits without asserting equality to physical length or a version tag.
    pub fn declared_length_bits(&self) -> Option<u32> {
        self.full().map(|p| u32_at(p, 8))
    }
    /// Explicitly borrow the opaque eyecatcher rather than assuming a fixed signature.
    pub fn eyecatcher_raw(&self) -> Option<&'a [u8]> {
        self.full().map(|p| &p[..8])
    }
    /// Inspect the raw WARN5 byte; nonzero values are not normalized to a boolean.
    pub fn warn5(&self) -> Option<u8> {
        self.full().map(|p| p[124])
    }
    /// Borrow all fixed warning bytes, including bytes without a native interpretation.
    pub fn warnings_raw(&self) -> Option<&'a [u8]> {
        self.full().map(|p| &p[120..131])
    }
    /// Borrow the fixed opaque program field without trimming or automatic formatting.
    pub fn errp_raw(&self) -> Option<&'a [u8]> {
        self.full().map(|p| &p[88..96])
    }
    /// Inspect the nonnegative checked ERRML byte count.
    pub fn errmc_length(&self) -> Option<usize> {
        self.full().map(|_| self.errmc_length)
    }
    /// Borrow precisely the declared ERRMC span; no unconfirmed canonical maximum is imposed.
    pub fn errmc(&self) -> Option<EncodedDiagnosticTextRef<'a>> {
        self.full()
            .map(|p| self.text(&p[18..18 + self.errmc_length]))
    }
    /// Borrow the strictly validated SQLSTATE encoding with its explicit server CCSID.
    pub fn sql_state(&self) -> Option<EncodedDiagnosticTextRef<'a>> {
        self.full().map(|p| self.text(&p[131..136]))
    }
    /// Borrow every byte following the supported full-form region.
    pub fn unknown_tail(&self) -> Option<&'a [u8]> {
        self.full().map(|p| &p[FULL_SQLCA..])
    }
    /// Gate every interpreted getter on one validated shape discriminator.
    fn full(&self) -> Option<&'a [u8]> {
        (self.shape == SqlcaShape::Full).then_some(self.payload)
    }
    /// Tie conversion metadata and encoded bytes to the retained envelope's lifetime.
    fn text(&self, bytes: &'a [u8]) -> EncodedDiagnosticTextRef<'a> {
        EncodedDiagnosticTextRef {
            bytes,
            ccsid: self.server_ccsid,
            backing: self.backing,
        }
    }
}

/// Empty message CPs contain no value; nonempty text preserves its uninterpreted two-byte prefix.
pub struct MessageRef<'a> {
    payload: &'a [u8],
    kind: MessageKind,
    backing: RawBackingKind,
}
impl<'a> MessageRef<'a> {
    /// Inspect which message CP supplied this record.
    pub fn kind(&self) -> MessageKind {
        self.kind
    }
    /// Explicitly borrow the entire original payload.
    pub fn raw(&self) -> &'a [u8] {
        self.payload
    }
    /// Empty is distinct from a present zero-length encoded value.
    pub fn has_data(&self) -> bool {
        !self.payload.is_empty()
    }
    /// Inspect the declared unsigned CCSID only when the prefix is present.
    pub fn ccsid(&self) -> Option<u16> {
        self.has_data()
            .then(|| u16::from_be_bytes([self.payload[0], self.payload[1]]))
    }
    /// Preserve text's second word without claiming it is an encoded length.
    pub fn prefix_opaque(&self) -> Option<&'a [u8]> {
        (self.has_data() && self.kind != MessageKind::Id).then(|| &self.payload[2..4])
    }
    /// Borrow only the encoded text, keeping empty CP distinct from present empty text.
    pub fn text(&self) -> Option<EncodedDiagnosticTextRef<'a>> {
        self.ccsid().map(|ccsid| EncodedDiagnosticTextRef {
            bytes: &self.payload[if self.kind == MessageKind::Id { 2 } else { 4 }..],
            ccsid,
            backing: self.backing,
        })
    }
}

/// Explicit text conversion borrows charged raw storage and never creates an owned String.
pub struct EncodedDiagnosticTextRef<'a> {
    bytes: &'a [u8],
    ccsid: u16,
    backing: RawBackingKind,
}
impl<'a> EncodedDiagnosticTextRef<'a> {
    /// Explicitly borrow all encoded bytes without normalization or trimming.
    pub fn expose(&self) -> &'a [u8] {
        self.bytes
    }
    /// Inspect the conversion CCSID; no invalid-to-default fallback exists.
    pub fn ccsid(&self) -> u16 {
        self.ccsid
    }
    /// Strictly validate/count UTF8 output under the current physical-byte and work policy.
    pub fn decoded_len(&self, work: &mut OperationWork<'_>) -> Result<usize> {
        work.limits()
            .check(physical_resource(self.backing), self.bytes.len())?;
        charge(work, self.bytes.len())?;
        codec(self.ccsid)?
            .decoded_len(self.bytes)
            .map_err(text_error)
    }
    /// Check input, output capacity, and all remaining passes before changing caller storage.
    pub fn decode_into(&self, out: &mut [u8], work: &mut OperationWork<'_>) -> Result<usize> {
        let length = self.decoded_len(work)?;
        if out.len() < length {
            return Err(Kind::OutputTooSmall.into());
        }
        charge(
            work,
            self.bytes
                .len()
                .checked_mul(2)
                .and_then(|n| n.checked_add(length))
                .ok_or(Kind::Overflow)?,
        )?;
        codec(self.ccsid)?
            .decode_into(self.bytes, out)
            .map_err(text_error)
    }
}

/// Full-form field validation never reads through a CP boundary into its neighbor.
fn validate_sqlca(
    payload: &[u8],
    ccsid: u16,
    work: &mut OperationWork<'_>,
) -> Result<(SqlcaShape, usize)> {
    charge(work, payload.len())?;
    if payload.is_empty() {
        return Ok((SqlcaShape::Empty, 0));
    }
    if payload.len() < FULL_SQLCA {
        return Ok((SqlcaShape::UnsupportedShort, 0));
    }
    let signed = i16::from_be_bytes([payload[16], payload[17]]);
    let length = usize::try_from(signed).map_err(|_| Kind::InvalidLength)?;
    let end = 18usize.checked_add(length).ok_or(Kind::Overflow)?;
    if end > payload.len() {
        return Err(Kind::InvalidLength.into());
    }
    let converter = codec(ccsid)?;
    // Count first: five encoded bytes can expand to fifteen UTF8 bytes. Reject that shape
    // before initializing scratch or performing the decoder's count/emit passes.
    charge(work, 5)?;
    if converter
        .decoded_len(&payload[131..136])
        .map_err(text_error)?
        != 5
    {
        return Err(Kind::InvalidValue.into());
    }
    charge(work, 20 + 5 * 2 + 5)?;
    let mut decoded = Zeroizing::new([0u8; 20]);
    let written = converter
        .decode_into(&payload[131..136], &mut decoded[..])
        .map_err(text_error)?;
    if written != 5
        || !decoded[..written]
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return Err(Kind::InvalidValue.into());
    }
    Ok((SqlcaShape::Full, length))
}
/// CP classification is local to SQL reply diagnostics, never request setter numbering.
fn is_diagnostic(code: u16) -> bool {
    matches!(code, 0x3801 | 0x3802 | 0x3803 | SQLCA)
}
/// Physical raw storage policy remains separate from scalar ValueBytes.
fn physical_resource(kind: RawBackingKind) -> Resource {
    match kind {
        RawBackingKind::Frame => Resource::FrameBytes,
        RawBackingKind::Expanded => Resource::ExpandedBytes,
        RawBackingKind::Row => Resource::RowBytes,
    }
}
/// Read only already validated full-form signed fields.
fn i32_at(bytes: &[u8], offset: usize) -> i32 {
    u32_at(bytes, offset) as i32
}
/// Fixed byte layouts use explicit network order rather than native alignment.
fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("validated diagnostic field"),
    )
}
/// Select a strict conversion context without copying or retaining rejected external contents.
fn codec(ccsid: u16) -> Result<StrictCodec> {
    StrictCodec::new(u32::from(ccsid)).map_err(text_error)
}
/// Conversion failures remain payload-free local classifications.
fn text_error(error: StrictError) -> DatabaseError {
    match error {
        StrictError::Unsupported => Kind::UnsupportedCcsid,
        StrictError::InvalidText | StrictError::Unmappable => Kind::InvalidValue,
        StrictError::OutputTooSmall => Kind::OutputTooSmall,
        StrictError::Overflow => Kind::Overflow,
    }
    .into()
}
/// Checked work admission includes each validation, conversion, and native allocation pass.
fn charge(work: &mut OperationWork<'_>, amount: usize) -> Result<()> {
    work.charge(u64::try_from(amount).map_err(|_| Kind::Overflow)?)
}

macro_rules! redacted { ($($ty:ty),*) => { $(
    impl fmt::Debug for $ty { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL diagnostic { redacted }") } }
    impl fmt::Display for $ty { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("SQL diagnostic { redacted }") } }
)* }; }
redacted!(
    DiagnosticReply,
    DiagnosticRef<'_>,
    SqlcaRef<'_>,
    MessageRef<'_>,
    EncodedDiagnosticTextRef<'_>
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{
        cell::RawRegion,
        limits::{DatabaseLimits, ENTRY_BYTES, RetainedLedger, WorkBudget},
    };
    #[test]
    fn metadata_charge_independently_includes_inline_and_actual_capacity() {
        let limits = DatabaseLimits::default();
        let ledger = RetainedLedger::new(&limits);
        let mut session = WorkBudget::new(limits);
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        let mut bytes = vec![0; 58];
        bytes[..4].copy_from_slice(&58u32.to_be_bytes());
        bytes[6..8].copy_from_slice(&[0xe0, 4]);
        bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
        for at in [40, 46, 52] {
            bytes[at..at + 6].copy_from_slice(&[0, 0, 0, 6, 0x38, 7]);
        }
        let raw = RawRegion::from_owned(RawBackingKind::Frame, bytes, &ledger, &mut work).unwrap();
        let envelope = ReplyEnvelope::parse(&raw, &mut work).unwrap();
        let before = ledger.used().unwrap();
        let owner = DiagnosticReply::parse(envelope, 65535, &mut work).unwrap();
        let expected = (size_of::<DiagnosticReply>()
            + owner.records.capacity() * size_of::<DiagnosticIndex>())
            as u64
            + ENTRY_BYTES;
        assert_eq!(owner.metadata_charge(), expected);
        assert_eq!(ledger.used().unwrap(), (before.0 + expected, before.1 + 1));
        assert_eq!(owner.record_count(), 3);
        drop(owner);
        assert!(ledger.used().unwrap().0 < before.0);
    }
    #[test]
    fn expanded_non_ascii_state_is_rejected_after_only_the_admitted_count_pass() {
        let converter = StrictCodec::new(290).unwrap();
        let mut payload = [0u8; 136];
        assert_eq!(
            converter
                .encode_into("ｱｱｱｱｱ", &mut payload[131..136])
                .unwrap(),
            5
        );
        assert_eq!(converter.decoded_len(&payload[131..136]).unwrap(), 15);
        let mut settings = DatabaseLimits::default().settings();
        // The operation starts at one, then visits the 136-byte payload and five input bytes.
        settings.set(Resource::OperationWork, 1 + 136 + 5);
        let mut session = WorkBudget::new(DatabaseLimits::new(settings).unwrap());
        let mut execution = session.execution();
        let mut work = execution.operation(&mut session).unwrap();
        assert_eq!(work.used(), (1, 0));
        assert_eq!(
            validate_sqlca(&payload, 290, &mut work).unwrap_err().kind(),
            Kind::InvalidValue
        );
        assert_eq!(work.used(), (142, 0));
    }
}
