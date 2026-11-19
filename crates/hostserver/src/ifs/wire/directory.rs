//! Directory LIST ATTRIBUTES follows ACS IFSListAttrsReq/Rep (IFS F2/F3).
use super::*;
use crate::ifs::{IfsEntry, IfsObjectKind, IfsPath, IfsTimestamp, MAX_PAGE_ROWS};

const LIST: u16 = 0x000a;
const ROW: u16 = 0x8005;
const NAME: u16 = 2;
const RESTART: u16 = 14;

pub(crate) enum DirectoryReply {
    Row { entry: IfsEntry, restart: [u8; 4] },
    Terminal(u16),
}

/// Encode only the exact path and the library-owned directory selection suffix.
pub(crate) fn selection(path: &IfsPath, codec: StrictCodec, listing: bool) -> Result<SecretBytes> {
    let path_text = path.expose();
    let suffix = if listing {
        if path.is_root() { "*" } else { "/*" }
    } else {
        ""
    };
    let path_len = codec
        .encoded_len(path_text)
        .map_err(|_| Error::new(E::InvalidField))?;
    let suffix_len = codec
        .encoded_len(suffix)
        .map_err(|_| Error::new(E::InvalidField))?;
    let len = path_len
        .checked_add(suffix_len)
        .ok_or_else(|| Error::new(E::InvalidLength))?;
    let mut out = buffer(len)?;
    codec
        .encode_into(path_text, &mut out[..path_len])
        .map_err(|_| Error::new(E::InvalidField))?;
    codec
        .encode_into(suffix, &mut out[path_len..])
        .map_err(|_| Error::new(E::InvalidField))?;
    Ok(SecretBytes::new(std::mem::take(&mut *out)))
}

pub(crate) fn request(
    selection: &SecretBytes,
    ccsid: u16,
    rows: u16,
    restart: Option<[u8; 4]>,
    limits: WireLimits,
) -> Result<Request> {
    if !(1..=MAX_PAGE_ROWS).contains(&rows) {
        return Err(Error::new(E::InvalidLimit));
    }
    let mut template = [0; 20];
    template[6..8].copy_from_slice(&ccsid.to_be_bytes());
    template[8..12].copy_from_slice(&1_u32.to_be_bytes());
    template[14..16].copy_from_slice(&rows.to_be_bytes());
    // The same unsorted selection was confirmed on both pages using CP14 (IFS F3).
    template[16..18].copy_from_slice(&1_u16.to_be_bytes());
    let mut points = [(NAME, selection.expose()), (RESTART, &[][..])];
    let count = if let Some(restart) = restart.as_ref() {
        points[1].1 = restart;
        2
    } else {
        1
    };
    Request::new(LIST, &template, &points[..count], limits)
}

pub(crate) fn reply(
    bytes: &[u8],
    correlation: u32,
    limits: WireLimits,
    codec: StrictCodec,
    level: u16,
) -> Result<DirectoryReply> {
    let view = file_frame(bytes, correlation, limits)?;
    let template = view.expose_template();
    let mut points = view.parameters()?;
    match view.header().request_id() {
        RETURN_CODE_REPLY
            if template.len() == 4 && template[..2] == [0, 0] && points.len() == 0 =>
        {
            Ok(DirectoryReply::Terminal(u16::from_be_bytes([
                template[2],
                template[3],
            ])))
        }
        ROW if template.starts_with(&[0, 1]) => {
            let name = points
                .next()
                .ok_or_else(|| Error::new(E::MissingParameter))?;
            if name.code_point() != NAME || points.next().is_some() {
                return Err(Error::new(E::UnexpectedReply));
            }
            parse_row(template, name.expose_data(), codec, level)
        }
        _ => Err(Error::new(E::UnexpectedReply)),
    }
}

fn time(bytes: &[u8]) -> Result<IfsTimestamp> {
    let seconds = i32::from_be_bytes(bytes[..4].try_into().expect("timestamp seconds"));
    let microseconds = u32::from_be_bytes(bytes[4..8].try_into().expect("timestamp microseconds"));
    if microseconds >= 1_000_000 {
        return Err(Error::new(E::InvalidField));
    }
    Ok(IfsTimestamp {
        seconds,
        microseconds,
    })
}

fn parse_row(
    template: &[u8],
    encoded: &[u8],
    codec: StrictCodec,
    level: u16,
) -> Result<DirectoryReply> {
    let extended = level >= 8 && level != 62708;
    // Restart at absolute position 77 is the last required field of either row layout.
    if template.len() < if extended { 72 } else { 61 } || encoded.is_empty() {
        return Err(Error::new(E::InvalidLength));
    }
    let size_bytes = if extended {
        let size = i64::from_be_bytes(template[61..69].try_into().expect("wide File size"));
        u64::try_from(size).map_err(|_| Error::new(E::InvalidField))?
    } else {
        u32::from_be_bytes(template[26..30].try_into().expect("narrow File size")).into()
    };
    let filesystem_type = extended.then(|| u16::from_be_bytes([template[69], template[70]]));
    let symbolic_link = match extended.then(|| template[71]) {
        Some(0) => Some(false),
        Some(1) => Some(true),
        _ => None,
    };
    let kind = match u16::from_be_bytes([template[34], template[35]]) {
        1 => IfsObjectKind::File,
        2 => IfsObjectKind::Directory,
        3 => IfsObjectKind::SymbolicLink,
        4 => IfsObjectKind::SystemObject,
        5 => IfsObjectKind::Fifo,
        6 => IfsObjectKind::CharacterDevice,
        7 => IfsObjectKind::BlockDevice,
        8 => IfsObjectKind::Socket,
        other => IfsObjectKind::Unknown(other),
    };
    let created = time(&template[2..10])?;
    let modified = time(&template[10..18])?;
    let accessed = time(&template[18..26])?;
    let len = codec
        .decoded_len(encoded)
        .map_err(|_| Error::new(E::InvalidField))?;
    let mut name = buffer(len)?;
    codec
        .decode_into(encoded, &mut name)
        .map_err(|_| Error::new(E::InvalidField))?;
    if name.is_empty() || name.contains(&0) {
        return Err(Error::new(E::InvalidField));
    }
    Ok(DirectoryReply::Row {
        restart: template[57..61]
            .try_into()
            .expect("four byte restart token"),
        entry: IfsEntry {
            name: SecretBytes::new(std::mem::take(&mut *name)),
            kind,
            size_bytes,
            attributes: u32::from_be_bytes(template[30..34].try_into().expect("File flags")),
            created,
            modified,
            accessed,
            filesystem_type,
            symbolic_link,
        },
    })
}

pub(crate) enum ContentReply {
    Tag(Option<u16>),
    Status(u16),
}

/// OA2 requires the open handle and flags distinct from name-based directory selection (IFS F6).
pub(crate) fn content_request(
    handle: &super::transfer::FileHandle,
    limits: WireLimits,
) -> Result<Request> {
    let mut template = [0; 20];
    template[2..6].copy_from_slice(handle.wire_bytes());
    template[8..12].copy_from_slice(&1_u32.to_be_bytes());
    template[14..16].copy_from_slice(&u16::MAX.to_be_bytes());
    template[16..18].copy_from_slice(&0x44_u16.to_be_bytes());
    Request::new(LIST, &template, &[], limits)
}

/// Only the terminal OA2 reply for this handle can supply content CCSID (IFS F6).
pub(crate) fn content_reply(
    bytes: &[u8],
    correlation: u32,
    limits: WireLimits,
    level: u16,
) -> Result<ContentReply> {
    let view = file_frame(bytes, correlation, limits)?;
    let template = view.expose_template();
    let points = view.parameters()?;
    match view.header().request_id() {
        RETURN_CODE_REPLY => {
            super::transfer::terminal_code(template, points.len()).map(ContentReply::Status)
        }
        ROW if template.len() == 8 && template[..2] == [0, 0] => {
            let mut object = points.filter(|p| p.code_point() == 15);
            let Some(attrs) = object.next() else {
                return Ok(ContentReply::Tag(None));
            };
            if object.next().is_some() {
                return Err(Error::new(E::DuplicateParameter));
            }
            let start = match level {
                0 => 126,
                0xf4f4 => 142,
                _ => 134,
            };
            let ccsid = attrs
                .expose_data()
                .get(start..start + 2)
                .ok_or_else(|| Error::new(E::Truncated))?;
            let ccsid = u16::from_be_bytes(ccsid.try_into().expect("bounded CCSID field"));
            Ok(ContentReply::Tag((ccsid != 0).then_some(ccsid)))
        }
        _ => Err(Error::new(E::UnexpectedReply)),
    }
}
