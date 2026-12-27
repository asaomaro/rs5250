//! OPEN, READ and CLOSE layouts follow ACS IFSOpenReq/Rep, IFSReadReq/Rep and IFSCloseReq/Rep (IFS F4).
use super::*;
use crate::ifs::{IfsOpenAttributes, IfsWriteMode};

const PATH: u16 = 2;
const OPEN: u16 = 0x0002;
const READ: u16 = 0x0003;
const WRITE: u16 = 0x0004;
const CLOSE: u16 = 0x0009;
const OPENED: u16 = 0x8002;
const DATA: u16 = 0x8003;
const CLOSED: u16 = 0x8004;
const WRITTEN: u16 = 0x800b;
const WRITE_DATA: u16 = 32;
pub(crate) const DATA_FRAME_OVERHEAD: usize = 30;
pub(crate) const CLOSE_WIRE_BYTES: usize = (20 + 21) + (20 + 8);

pub(crate) struct FileHandle(Zeroizing<[u8; 4]>);
impl FileHandle {
    pub(super) fn wire_bytes(&self) -> &[u8; 4] {
        &self.0
    }
}
pub(crate) struct OpenFile {
    pub(crate) handle: FileHandle,
    pub(crate) attributes: IfsOpenAttributes,
}
pub(crate) enum OpenReply {
    Opened(OpenFile),
    Rejected(u16),
}
pub(crate) enum ReadReply<'a> {
    Data { bytes: &'a [u8], more: bool },
    Status(u16),
}

const LEGACY_DATASTREAM_LEVEL: u16 = 0xF4F4;

const fn uses_narrow_offsets(level: u16) -> bool {
    level < 16 || level == LEGACY_DATASTREAM_LEVEL
}

/// A File request with the older descriptor must remain within its signed offset domain.
pub(crate) fn max_offset(level: u16) -> u64 {
    if uses_narrow_offsets(level) {
        i32::MAX as u64
    } else {
        i64::MAX as u64
    }
}

pub(crate) fn open_read(
    path: &SecretBytes,
    ccsid: u16,
    level: u16,
    limits: WireLimits,
) -> Result<Request> {
    open_request(path, ccsid, level, limits, OpenAccess::Read)
}

pub(crate) fn open_write(
    path: &SecretBytes,
    path_ccsid: u16,
    level: u16,
    limits: WireLimits,
    mode: IfsWriteMode,
    data_ccsid: u16,
) -> Result<Request> {
    open_request(
        path,
        path_ccsid,
        level,
        limits,
        OpenAccess::Write { mode, data_ccsid },
    )
}

enum OpenAccess {
    Read,
    Write { mode: IfsWriteMode, data_ccsid: u16 },
}

fn open_request(
    path: &SecretBytes,
    path_ccsid: u16,
    level: u16,
    limits: WireLimits,
    access: OpenAccess,
) -> Result<Request> {
    let (intent, duplicate, data_ccsid, sharing) = match access {
        OpenAccess::Read => (1_u16, 8_u16, path_ccsid, u16::MAX),
        OpenAccess::Write { mode, data_ccsid } => {
            // ACS checkAccess uses server defaults for an exclusive creation (IFS F5).
            let (duplicate, sharing) = match mode {
                IfsWriteMode::CreateNew => (4, 0),
                IfsWriteMode::ReplaceExisting => (16, u16::MAX),
                IfsWriteMode::UpdateExisting { .. } => (8, u16::MAX),
            };
            (2, duplicate, data_ccsid, sharing)
        }
    };
    let mut template = [0_u8; 44];
    template[2..4].copy_from_slice(&path_ccsid.to_be_bytes());
    template[4..8].copy_from_slice(&1_u32.to_be_bytes());
    template[8..10].copy_from_slice(&data_ccsid.to_be_bytes());
    template[10..12].copy_from_slice(&intent.to_be_bytes());
    template[12..14].copy_from_slice(&sharing.to_be_bytes());
    template[16..18].copy_from_slice(&duplicate.to_be_bytes());
    template[26..28].copy_from_slice(&1_u16.to_be_bytes());
    let width = if uses_narrow_offsets(level) { 36 } else { 44 };
    Request::new(OPEN, &template[..width], &[(PATH, path.expose())], limits)
}

pub(crate) fn minimum_open_reply(level: u16) -> usize {
    20 + if uses_narrow_offsets(level) { 46 } else { 77 }
}

pub(crate) fn parse_open(
    bytes: &[u8],
    correlation: u32,
    limits: WireLimits,
    level: u16,
) -> Result<OpenReply> {
    let view = file_frame(bytes, correlation, limits)?;
    let template = view.expose_template();
    let points = view.parameters()?;
    match view.header().request_id() {
        RETURN_CODE_REPLY => terminal_code(template, points.len()).map(OpenReply::Rejected),
        OPENED if template.starts_with(&[0, 0]) => {
            if template.len() < minimum_open_reply(level) - 20 {
                return Err(Error::new(E::Truncated));
            }
            let handle = template[2..6].try_into().expect("admitted OPEN handle");
            if handle == [u8::MAX; 4] {
                return Err(Error::new(E::InvalidField));
            }
            let size_bytes = if uses_narrow_offsets(level) {
                u32::from_be_bytes(template[42..46].try_into().expect("narrow OPEN size")).into()
            } else {
                let size = i64::from_be_bytes(template[69..77].try_into().expect("wide OPEN size"));
                u64::try_from(size).map_err(|_| Error::new(E::InvalidField))?
            };
            Ok(OpenReply::Opened(OpenFile {
                handle: FileHandle(Zeroizing::new(handle)),
                attributes: IfsOpenAttributes { size_bytes },
            }))
        }
        _ => Err(Error::new(E::UnexpectedReply)),
    }
}

pub(crate) fn read_request(
    handle: &FileHandle,
    offset: u64,
    bytes: usize,
    level: u16,
    limits: WireLimits,
) -> Result<Request> {
    if offset > max_offset(level) || bytes == 0 {
        return Err(Error::new(E::InvalidField));
    }
    let count = u32::try_from(bytes).map_err(|_| Error::new(E::InvalidLength))?;
    let mut template = [0; 38];
    template[2..6].copy_from_slice(&*handle.0);
    template[14..18].copy_from_slice(&count.to_be_bytes());
    let width = if uses_narrow_offsets(level) {
        template[10..14].copy_from_slice(&(offset as u32).to_be_bytes());
        22
    } else {
        template[30..38].copy_from_slice(&offset.to_be_bytes());
        38
    };
    Request::new(READ, &template[..width], &[], limits)
}

pub(crate) fn parse_read(
    bytes: &[u8],
    correlation: u32,
    limits: WireLimits,
) -> Result<ReadReply<'_>> {
    let view = file_frame(bytes, correlation, limits)?;
    let template = view.expose_template();
    let mut points = view.parameters()?;
    match view.header().request_id() {
        RETURN_CODE_REPLY => terminal_code(template, points.len()).map(ReadReply::Status),
        DATA if template.len() == 4 && matches!(&template[..2], [0, 0] | [0, 1]) => {
            let data = points
                .next()
                .ok_or_else(|| Error::new(E::MissingParameter))?;
            if points.next().is_some() {
                return Err(Error::new(E::UnexpectedReply));
            }
            // IFSReadRep identifies data by the single LL/CP at this position (IFS F4).
            Ok(ReadReply::Data {
                bytes: data.expose_data(),
                more: template[1] == 1,
            })
        }
        _ => Err(Error::new(E::UnexpectedReply)),
    }
}

pub(crate) const MINIMUM_WRITE_REPLY: usize = 20 + 12;

pub(crate) fn write_overhead(level: u16) -> usize {
    20 + write_template(level) + 6
}

fn write_template(level: u16) -> usize {
    if uses_narrow_offsets(level) { 18 } else { 34 }
}

pub(crate) struct WriteChunk<'a> {
    pub(crate) offset: u64,
    pub(crate) data: &'a [u8],
    pub(crate) more: bool,
    pub(crate) force_to_storage: bool,
}

pub(crate) enum WriteReply {
    Count(usize),
    Status(u16),
}

/// IFSWriteReq uses a 32/64-bit offset and raw CCSID independently of the OPEN tag (IFS F5).
pub(crate) fn write_request(
    handle: &FileHandle,
    chunk: WriteChunk<'_>,
    level: u16,
    limits: WireLimits,
) -> Result<Request> {
    if chunk.offset > max_offset(level) || chunk.data.is_empty() {
        return Err(Error::new(E::InvalidField));
    }
    let mut template = [0; 34];
    template[1] = u8::from(chunk.more);
    template[2..6].copy_from_slice(handle.wire_bytes());
    template[14..16].copy_from_slice(&(2 + u16::from(chunk.force_to_storage)).to_be_bytes());
    template[16..18].copy_from_slice(&u16::MAX.to_be_bytes());
    if uses_narrow_offsets(level) {
        template[10..14].copy_from_slice(&(chunk.offset as u32).to_be_bytes());
    } else {
        template[26..34].copy_from_slice(&chunk.offset.to_be_bytes());
    }
    Request::new(
        WRITE,
        &template[..write_template(level)],
        &[(WRITE_DATA, chunk.data)],
        limits,
    )
}

/// Only a correlated IFSWriteRep with a valid unwritten count acknowledges payload bytes.
pub(crate) fn parse_write(
    bytes: &[u8],
    correlation: u32,
    limits: WireLimits,
    chunk: usize,
) -> Result<WriteReply> {
    let view = file_frame(bytes, correlation, limits)?;
    let template = view.expose_template();
    let points = view.parameters()?.len();
    match view.header().request_id() {
        RETURN_CODE_REPLY => terminal_code(template, points).map(WriteReply::Status),
        WRITTEN if template.len() >= MINIMUM_WRITE_REPLY - 20 => {
            let rc = terminal_code(&template[..4], points)?;
            if rc != 0 {
                return Ok(WriteReply::Status(rc));
            }
            let count = u32::from_be_bytes(
                template[8..12]
                    .try_into()
                    .expect("admitted unwritten count"),
            ) as usize;
            chunk
                .checked_sub(count)
                .map(WriteReply::Count)
                .ok_or_else(|| Error::new(E::InvalidField))
        }
        _ => Err(Error::new(E::UnexpectedReply)),
    }
}

pub(crate) fn close_request(handle: &FileHandle, limits: WireLimits) -> Result<Request> {
    let mut template = [0; 21];
    template[2..6].copy_from_slice(&*handle.0);
    template[6..8].copy_from_slice(&2_u16.to_be_bytes());
    template[8..10].copy_from_slice(&u16::MAX.to_be_bytes());
    template[10..12].copy_from_slice(&100_u16.to_be_bytes());
    Request::new(CLOSE, &template, &[], limits)
}

pub(crate) fn parse_close(frame: &[u8], correlation: u32, limits: WireLimits) -> Result<u16> {
    let view = file_frame(frame, correlation, limits)?;
    let template = view.expose_template();
    let cps = view.parameters()?.len();
    match view.header().request_id() {
        RETURN_CODE_REPLY => terminal_code(template, cps),
        // The dedicated IFSCloseRep has four more fixed bytes in the live reply (IFS F4).
        CLOSED if template.len() == 8 => terminal_code(&template[..4], cps),
        _ => Err(Error::new(E::UnexpectedReply)),
    }
}
