//! QGY fixed requests and responses from ACS ListUtilities / ObjectList (lists research F1–F3, F8).
pub(crate) mod spool;
use super::{
    JobEntry, JobFilter, JobInformation, JobNumber, JobStatus, JobType, Membership, NameSelection,
    ObjectEntry, ObjectLibraries, ObjectQuery, ProfileKind, UserEntry, UserQuery, UserSelection,
};
use crate::{
    program::{
        HostCapabilities, Parameter,
        error::{ErrorKind as E, Result},
        names::{Library, ObjectName, ProgramName, QualifiedObject},
        values::text_error,
        wire::{CallReply, Output},
    },
    secret::SecretBytes,
};
use ts5250_ebcdic::strict::StrictCodec;
use zeroize::Zeroizing;

pub(crate) const INFO_LEN: usize = 80;
const ERROR_LEN: usize = 8;
pub(crate) const OBJECT_LEN: usize = 36;
pub(crate) const USER_LEN: usize = 228;
pub(crate) const JOB_LEN: usize = 60;
const JOB_SELECTION_LEN: usize = 108;
const CURRENT_JOB_RECEIVER_LEN: usize = 128;

/// The handle is intentionally opaque and is owned only by the current Command operation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Handle([u8; 4]);

pub(crate) struct Info {
    pub handle: Handle,
    pub total: usize,
    pub returned: usize,
    pub width: usize,
    pub bytes: usize,
    pub first: usize,
    pub status: u8,
}
impl Info {
    /// The fixed information record can carry pending width zero (design D3).
    fn decode(bytes: &[u8; INFO_LEN]) -> Result<Self> {
        if !matches!(bytes[16], 0xc3 | 0xd7) {
            return Err(E::InvalidRecord.into());
        }
        Ok(Self {
            handle: Handle(bytes[8..12].try_into().expect("fixed metadata slice")),
            total: nonnegative(bytes, 0)?,
            returned: nonnegative(bytes, 4)?,
            width: nonnegative(bytes, 12)?,
            bytes: nonnegative(bytes, 32)?,
            first: nonnegative(bytes, 36)?,
            status: bytes[30],
        })
    }

    pub(crate) fn meta_only(&self, width: usize) -> Result<()> {
        let valid_width =
            self.width == width || matches!(self.status, 0xf0 | 0xf1) && self.width == 0;
        if !valid_width || (self.returned, self.bytes, self.first) != (0, 0, 0) {
            return Err(E::InvalidRecord.into());
        }
        Ok(())
    }

    /// Check arithmetic and exact progress before interpreting any rows.
    pub(crate) fn page(&self, baseline: &Self, first: usize, requested: usize) -> Result<()> {
        if self.handle != baseline.handle
            || self.status != 0xf2
            || self.total != baseline.total
            || self.width != baseline.width
            || self.first != first
            || !(1..=requested).contains(&self.returned)
            || first
                .checked_add(self.returned - 1)
                .is_none_or(|last| last > self.total)
            || self.returned.checked_mul(self.width) != Some(self.bytes)
        {
            return Err(E::InvalidRecord.into());
        }
        Ok(())
    }
}

pub(crate) struct Request {
    pub name: ProgramName,
    pub args: Vec<Parameter>,
    pub info_arg: Option<usize>,
    pub error_arg: usize,
    pub definition_arg: Option<usize>,
}
fn request(
    program: &str,
    args: Vec<Parameter>,
    info_arg: Option<usize>,
    error_arg: usize,
) -> Result<Request> {
    Ok(Request {
        name: ProgramName::new(QualifiedObject::new(
            Library::Name(ObjectName::new("QSYS")?),
            ObjectName::new(program)?,
        )),
        args,
        info_arg,
        error_arg,
        definition_arg: None,
    })
}
fn input(bytes: impl Into<Vec<u8>>) -> Parameter {
    Parameter::input(SecretBytes::new(bytes.into()))
}
fn number(n: i32) -> Parameter {
    input(n.to_be_bytes())
}
fn error_parameter() -> Result<Parameter> {
    Parameter::input_output(SecretBytes::new(0_i32.to_be_bytes().into()), ERROR_LEN)
}
fn fixed<const N: usize>(codec: StrictCodec, value: &str) -> Result<[u8; N]> {
    let mut output = [0x40; N];
    codec.encode_into(value, &mut output).map_err(text_error)?;
    Ok(output)
}
fn selection(codec: StrictCodec, selection: &NameSelection) -> Result<[u8; 10]> {
    match selection {
        NameSelection::Exact(name) => fixed(codec, name.expose()),
        NameSelection::Prefix(name) => fixed(codec, &format!("{}*", name.expose())),
        NameSelection::All => fixed(codec, "*ALL"),
    }
}

/// The QGY control fields and ACS fixed identifiers are encoded as EBCDIC bytes.
pub(crate) fn codec(caps: HostCapabilities) -> Result<StrictCodec> {
    let codec = StrictCodec::new(caps.job_ccsid).map_err(text_error)?;
    let mut sentinel = [0; 3];
    if codec.encode_into(" *0", &mut sentinel).ok() != Some(sentinel.len())
        || sentinel != [0x40, 0x5c, 0xf0]
    {
        return Err(E::UnsupportedCcsid.into());
    }
    Ok(codec)
}

pub(crate) fn open_objects(codec: StrictCodec, query: &ObjectQuery) -> Result<Request> {
    let library = match &query.libraries {
        ObjectLibraries::Named(name) => fixed::<10>(codec, name.expose())?,
        ObjectLibraries::LibraryList => fixed(codec, "*LIBL")?,
    };
    let mut qualified = [0; 20];
    qualified[..10].copy_from_slice(&selection(codec, &query.name)?);
    qualified[10..].copy_from_slice(&library);
    let kind: [u8; 10] = match &query.object_type {
        Some(name) => fixed(codec, &format!("*{}", name.expose()))?,
        None => fixed(codec, "*ALL")?,
    };
    let mut authority = [0; 28];
    authority[..4].copy_from_slice(&28_i32.to_be_bytes());
    authority[4..8].copy_from_slice(&1_i32.to_be_bytes());
    let mut selection = [0; 21];
    for (slot, value) in selection
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip([21_i32, 0, 20, 1, 0])
    {
        *slot = value.to_be_bytes();
    }
    selection[20] = 0x5c;
    request(
        "QGYOLOBJ",
        vec![
            input([]),
            number(0),
            Parameter::output(INFO_LEN)?,
            number(-1),
            number(0),
            input(qualified),
            input(kind),
            input(authority),
            input(selection),
            number(0),
            input([]),
            error_parameter()?,
        ],
        Some(2),
        11,
    )
}

/// AUTU0250 extends ACS UserList's basic profile fields with the observed group vector (F4).
pub(crate) fn open_users(codec: StrictCodec, query: &UserQuery) -> Result<Request> {
    let (criteria, group) = match &query.selection {
        UserSelection::All => ("*ALL", "*NONE"),
        UserSelection::Users => ("*USER", "*NONE"),
        UserSelection::Groups => ("*GROUP", "*NONE"),
        UserSelection::Members(Membership::Group(group)) => ("*MEMBER", group.expose()),
        UserSelection::Members(Membership::NoGroup) => ("*MEMBER", "*NOGROUP"),
    };
    request(
        "QGYOLAUS",
        vec![
            input([]),
            number(0),
            Parameter::output(INFO_LEN)?,
            number(-1),
            input(fixed::<8>(codec, "AUTU0250")?),
            input(fixed::<10>(codec, criteria)?),
            input(fixed::<10>(codec, group)?),
            error_parameter()?,
            input(selection(codec, &query.name)?),
        ],
        Some(2),
        7,
    )
}

/// Use the same connection's QUSRJOBI tuple before issuing a scoped OLJS0200 (F5).
pub(crate) fn current_job(codec: StrictCodec) -> Result<Request> {
    request(
        "QUSRJOBI",
        vec![
            Parameter::output(CURRENT_JOB_RECEIVER_LEN)?,
            number(CURRENT_JOB_RECEIVER_LEN as i32),
            input(fixed::<8>(codec, "JOBI0100")?),
            input(fixed::<26>(codec, "*")?),
            input(fixed::<16>(codec, "")?),
            error_parameter()?,
        ],
        None,
        5,
    )
}

pub(crate) struct CurrentJob(Zeroizing<[u8; 26]>);

pub(crate) fn job_anchor(codec: StrictCodec, reply: &CallReply) -> Result<CurrentJob> {
    let receiver = output(reply, 0)?;
    let actual = receiver.actual_len().ok_or(E::InvalidRecord)?;
    if !(34..=CURRENT_JOB_RECEIVER_LEN).contains(&actual) {
        return Err(E::InvalidRecord.into());
    }
    let mut prefix = Zeroizing::new([0; 34]);
    receiver.copy_range_into(0..34, &mut *prefix)?;
    let returned = nonnegative(&*prefix, 0)?;
    let available = nonnegative(&*prefix, 4)?;
    if !(34..=actual).contains(&returned) || available < returned {
        return Err(E::InvalidRecord.into());
    }
    job_identity(codec, &prefix[8..])?;
    let mut identity = Zeroizing::new([0; 26]);
    identity.copy_from_slice(&prefix[8..]);
    Ok(CurrentJob(identity))
}

pub(crate) fn open_matching_jobs(codec: StrictCodec, filter: &JobFilter) -> Result<Request> {
    let mut record = [0; JOB_SELECTION_LEN];
    record[..10].copy_from_slice(&selection(codec, &filter.name)?);
    record[10..20].copy_from_slice(&selection(codec, &filter.user)?);
    let number = filter.number.as_ref().map_or("*ALL", JobNumber::expose);
    record[20..26].copy_from_slice(&fixed::<6>(codec, number)?);
    record[26] = fixed::<1>(codec, filter.job_type.map_or("*", JobType::wire_code))?[0];
    open_jobs(codec, record)
}

pub(crate) fn open_current_job(codec: StrictCodec, anchor: &CurrentJob) -> Result<Request> {
    let mut record = [0; JOB_SELECTION_LEN];
    record[..26].copy_from_slice(&*anchor.0);
    record[26] = 0x5c;
    open_jobs(codec, record)
}

fn open_jobs(codec: StrictCodec, selection: [u8; JOB_SELECTION_LEN]) -> Result<Request> {
    // ACS JobList requests the four-byte definition count even with no extra keys (F5).
    let mut request = request(
        "QGYOLJOB",
        vec![
            input([]),
            number(0),
            input(fixed::<8>(codec, "OLJB0200")?),
            Parameter::output(4)?,
            number(4),
            Parameter::output(INFO_LEN)?,
            number(-1),
            number(0),
            input(selection),
            number(JOB_SELECTION_LEN as i32),
            number(0),
            input([]),
            error_parameter()?,
            input(fixed::<8>(codec, "OLJS0200")?),
        ],
        Some(5),
        12,
    )?;
    request.definition_arg = Some(3);
    Ok(request)
}

pub(crate) fn zero_definition(reply: &CallReply, index: usize) -> Result<()> {
    if fixed_output::<4>(reply, index)? != [0; 4] {
        return Err(E::InvalidRecord.into());
    }
    Ok(())
}

pub(crate) fn get(handle: Handle, width: usize, count: usize, first: usize) -> Result<Request> {
    let bytes = width.checked_mul(count).ok_or(E::Overflow)?;
    let receiver = if bytes == 0 {
        input([])
    } else {
        Parameter::output(bytes)?
    };
    request(
        "QGYGTLE",
        vec![
            receiver,
            number(i32::try_from(bytes).map_err(|_| E::Overflow)?),
            input(handle.0),
            Parameter::output(INFO_LEN)?,
            number(i32::try_from(count).map_err(|_| E::Overflow)?),
            number(i32::try_from(first).map_err(|_| E::Overflow)?),
            error_parameter()?,
        ],
        Some(3),
        6,
    )
}

pub(crate) fn close(handle: Handle) -> Result<Request> {
    request(
        "QGYCLST",
        vec![input(handle.0), error_parameter()?],
        None,
        1,
    )
}

fn output(reply: &CallReply, index: usize) -> Result<Output<'_>> {
    (0..reply.output_count())
        .filter_map(|ordinal| reply.output(ordinal))
        .find(|o| o.argument_index() == index)
        .ok_or_else(|| E::InvalidRecord.into())
}
fn fixed_output<const N: usize>(reply: &CallReply, index: usize) -> Result<[u8; N]> {
    let output = output(reply, index)?;
    if output.actual_len() != Some(N) {
        return Err(E::InvalidRecord.into());
    }
    let mut data = [0; N];
    output.copy_into(&mut data)?;
    Ok(data)
}

/// RC rejection carries Program diagnostics. A normal Program envelope also needs API success.
pub(crate) fn api_status(reply: &CallReply, index: usize) -> Result<bool> {
    let error = fixed_output::<ERROR_LEN>(reply, index)?;
    if error[..4] != [0; 4] || i32::from_be_bytes(error[4..].try_into().expect("ERRC width")) < 0 {
        return Err(E::InvalidRecord.into());
    }
    Ok(error[4..] == [0; 4])
}

pub(crate) fn info(reply: &CallReply, index: usize) -> Result<Info> {
    Info::decode(&fixed_output(reply, index)?)
}

pub(crate) fn page_bytes(reply: &CallReply, bytes: usize) -> Result<Zeroizing<Vec<u8>>> {
    let receiver = output(reply, 0)?;
    if receiver
        .actual_len()
        .is_none_or(|len| len < bytes || len > receiver.requested_capacity())
    {
        return Err(E::InvalidRecord.into());
    }
    // Program can omit a zero suffix, including the final row's reserved fields.
    let mut page = Zeroizing::new(Vec::new());
    page.try_reserve_exact(bytes)
        .map_err(|_| E::AllocationFailed)?;
    page.resize(bytes, 0);
    receiver.copy_range_into(0..bytes, &mut page)?;
    Ok(page)
}

fn nonnegative(data: &[u8], at: usize) -> Result<usize> {
    let raw = data.get(at..at + 4).ok_or(E::InvalidRecord)?;
    usize::try_from(i32::from_be_bytes(
        raw.try_into().expect("four-byte integer"),
    ))
    .map_err(|_| E::InvalidRecord.into())
}

fn name(codec: StrictCodec, mut raw: &[u8]) -> Result<ObjectName> {
    while let Some(prefix) = raw.strip_suffix(&[0x40]) {
        raw = prefix;
    }
    let mut decoded = [0; 40];
    let len = codec.decode_into(raw, &mut decoded).map_err(text_error)?;
    let text = std::str::from_utf8(&decoded[..len]).map_err(|_| E::InvalidText)?;
    ObjectName::new(text)
}

pub(crate) fn object(codec: StrictCodec, row: &[u8]) -> Result<ObjectEntry> {
    if row.len() != OBJECT_LEN || nonnegative(row, 32)? != 0 || row[20] != 0x5c {
        return Err(E::InvalidRecord.into());
    }
    Ok(ObjectEntry {
        name: name(codec, &row[..10])?,
        library: name(codec, &row[10..20])?,
        object_type: name(codec, &row[21..30])?,
    })
}

fn flag(value: u8) -> Result<bool> {
    match value {
        0xf0 => Ok(false),
        0xf1 => Ok(true),
        _ => Err(E::InvalidRecord.into()),
    }
}

fn description(codec: StrictCodec, raw: &[u8]) -> Result<SecretBytes> {
    let bytes = codec.decoded_len(raw).map_err(text_error)?;
    let mut decoded = Zeroizing::new(Vec::new());
    decoded
        .try_reserve_exact(bytes)
        .map_err(|_| E::AllocationFailed)?;
    decoded.resize(bytes, 0);
    codec.decode_into(raw, &mut decoded).map_err(text_error)?;
    let text = std::str::from_utf8(&decoded).map_err(|_| E::InvalidText)?;
    // Match ACS UserList's trimming for profile display text, preserving interior whitespace.
    let text = text.trim_matches(|character| character <= ' ');
    let mut result = Vec::new();
    result
        .try_reserve_exact(text.len())
        .map_err(|_| E::AllocationFailed)?;
    result.extend_from_slice(text.as_bytes());
    Ok(SecretBytes::new(result))
}

pub(crate) fn user(codec: StrictCodec, row: &[u8]) -> Result<UserEntry> {
    if row.len() != USER_LEN {
        return Err(E::InvalidRecord.into());
    }
    let count = nonnegative(row, 64)?;
    if count > 16 {
        return Err(E::InvalidRecord.into());
    }
    let kind = if flag(row[10])? {
        ProfileKind::Group
    } else {
        ProfileKind::User
    };
    let has_members = flag(row[11])?;
    let mut groups = Vec::new();
    groups
        .try_reserve_exact(count)
        .map_err(|_| E::AllocationFailed)?;
    for group in row[68..68 + count * 10].as_chunks::<10>().0 {
        groups.push(name(codec, group)?);
    }
    Ok(UserEntry {
        name: name(codec, &row[..10])?,
        kind,
        has_members,
        description: description(codec, &row[12..62])?,
        groups,
    })
}

fn job_identity(
    codec: StrictCodec,
    identity: &[u8],
) -> Result<(ObjectName, ObjectName, JobNumber)> {
    let mut number = Zeroizing::new([0; 6]);
    let len = codec
        .decode_into(&identity[20..26], &mut *number)
        .map_err(text_error)?;
    let text = std::str::from_utf8(&number[..len]).map_err(|_| E::InvalidText)?;
    Ok((
        name(codec, &identity[..10])?,
        name(codec, &identity[10..20])?,
        JobNumber::new(text)?,
    ))
}

fn letter(codec: StrictCodec, byte: u8) -> Result<Option<u8>> {
    if byte == 0x40 {
        return Ok(None);
    }
    let mut output = [0; 1];
    if codec
        .decode_into(&[byte], &mut output)
        .map_err(text_error)?
        != 1
        || !output[0].is_ascii_uppercase()
    {
        return Err(E::InvalidRecord.into());
    }
    Ok(Some(output[0]))
}

pub(crate) fn job(codec: StrictCodec, row: &[u8], anchor: Option<&CurrentJob>) -> Result<JobEntry> {
    if row.len() != JOB_LEN || anchor.is_some_and(|a| row[..26] != *a.0) {
        return Err(E::InvalidRecord.into());
    }
    let (name, user, number) = job_identity(codec, &row[..26])?;
    let information = match row[56] {
        0xd3 => JobInformation::Unavailable,
        0x40 => {
            let mut status = [0; 10];
            let len = codec
                .decode_into(&row[42..52], &mut status)
                .map_err(text_error)?;
            let status = std::str::from_utf8(&status[..len]).map_err(|_| E::InvalidText)?;
            let status = match status.trim_end_matches(' ') {
                "*ACTIVE" => Some(JobStatus::Active),
                "*JOBQ" => Some(JobStatus::JobQueue),
                "*OUTQ" => Some(JobStatus::OutputQueue),
                "" => None,
                _ => return Err(E::InvalidRecord.into()),
            };
            JobInformation::Available {
                status,
                job_type: letter(codec, row[52])?
                    .map(JobType::from_code)
                    .transpose()?,
                subtype: letter(codec, row[53])?.map(char::from),
            }
        }
        _ => return Err(E::InvalidRecord.into()),
    };
    Ok(JobEntry {
        name,
        user,
        number,
        information,
    })
}
