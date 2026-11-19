//! QGY fixed requests and responses from ACS ListUtilities / ObjectList (lists research F1–F3, F8).
use super::{NameSelection, ObjectEntry, ObjectLibraries, ObjectQuery};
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
