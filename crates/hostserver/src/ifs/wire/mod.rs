//! File exchange attributes follow ACS IFSExchangeAttrReq/Rep and IFSFileDescriptorImplRemote (IFS F1).
use crate::{
    error::{Error, ErrorKind as E},
    limits::WireLimits,
    secret::SecretBytes,
    wire::{FrameView, HeaderFields, encode_frame_into, encoded_frame_len},
};
use ts5250_ebcdic::strict::StrictCodec;
use zeroize::Zeroizing;

pub(crate) mod directory;
pub(crate) mod mutation;
pub(crate) mod transfer;

pub(crate) const FRAME_CAP: usize = 256 * 1024;
pub(crate) const CP_CAP: u16 = 32;
const SERVER_ID: u16 = 0xe002;
const CP_CCSIDS: u16 = 10;
const ATTRIBUTES_REQUEST: u16 = 0x0016;
const ATTRIBUTES_REPLY: u16 = 0x8009;
const RETURN_CODE_REPLY: u16 = 0x8001;
const ATTRIBUTES_TEMPLATE: usize = 10;
const USE_GMT_AND_PC_PATTERNS: u16 = 0x0006;

type Result<T> = std::result::Result<T, Error>;

/// The selected service limits carry the remote ceiling separately from local admission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Attributes {
    pub(crate) level: u16,
    pub(crate) path_ccsid: u16,
    pub(crate) maximum_block: u32,
}

pub(crate) enum AttributesReply {
    Selected(Attributes),
    Refused(u16),
}

fn offer(version: u32) -> (u16, &'static [u16]) {
    let level = match version {
        0x60100.. => 16,
        0x50300.. => 8,
        0x40500.. => 2,
        _ => 0,
    };
    let encodings: &[u16] = match level {
        0 => &[61952],
        2 => &[13488, 61952],
        _ => &[1200, 13488, 61952],
    };
    (level, encodings)
}

pub(crate) fn request_attributes(
    version: u32,
    correlation: u32,
    limits: WireLimits,
) -> Result<SecretBytes> {
    let (level, encodings) = offer(version);
    let mut template = [0; ATTRIBUTES_TEMPLATE];
    template[2..4].copy_from_slice(&level.to_be_bytes());
    template[4..6].copy_from_slice(&USE_GMT_AND_PC_PATTERNS.to_be_bytes());
    // A host block offer can advertise a gigabyte. Local receive and data limits stay authoritative.
    template[6..10].copy_from_slice(&u32::MAX.to_be_bytes());
    let mut encoded = [0; 6];
    for (dst, ccsid) in encoded.as_chunks_mut::<2>().0.iter_mut().zip(encodings) {
        dst.copy_from_slice(&ccsid.to_be_bytes());
    }
    Ok(Request::new(
        ATTRIBUTES_REQUEST,
        &template,
        &[(CP_CCSIDS, &encoded[..encodings.len() * 2])],
        limits,
    )?
    .bind(correlation))
}

pub(crate) struct Request(Zeroizing<Vec<u8>>);
impl Request {
    fn new(id: u16, template: &[u8], cps: &[(u16, &[u8])], limits: WireLimits) -> Result<Self> {
        let len = encoded_frame_len(template, cps, limits)?;
        let mut bytes = buffer(len)?;
        encode_frame_into(
            HeaderFields {
                attributes: 0,
                server_id: SERVER_ID,
                instance: 0,
                correlation: 0,
                request_id: id,
            },
            template,
            cps,
            &mut bytes,
            limits,
        )?;
        Ok(Self(bytes))
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    /// The exchange owner installs the correlation after local size admission.
    pub(crate) fn bind(mut self, correlation: u32) -> SecretBytes {
        self.0[12..16].copy_from_slice(&correlation.to_be_bytes());
        SecretBytes::new(std::mem::take(&mut *self.0))
    }
}

fn buffer(len: usize) -> Result<Zeroizing<Vec<u8>>> {
    let mut bytes = Zeroizing::new(Vec::new());
    bytes
        .try_reserve_exact(len)
        .map_err(|_| Error::new(E::AllocationFailed))?;
    bytes.resize(len, 0);
    Ok(bytes)
}

/// Admit a complete File envelope before interpreting its stage-specific template.
fn file_frame(buffer: &[u8], correlation: u32, limits: WireLimits) -> Result<FrameView<'_>> {
    let view = FrameView::parse_exact(buffer, limits)?;
    let header = view.header();
    if header.server_id() != SERVER_ID
        || header.correlation() != correlation
        || header.instance() != 0
        || header.attributes() != 0
    {
        return Err(Error::new(E::UnexpectedReply));
    }
    Ok(view)
}

/// File's known business failures are separate from paging, data progress, and EOF.
pub(crate) fn known_refusal(code: u16) -> bool {
    matches!(code, 1..=17 | 19..=21 | 23..=25 | 32..=34 | 3391..=3396 | 4636 | 4692 | 4702)
}

/// Refusals about the conversation prevent reuse even with a fully matched terminal.
pub(crate) fn usable_after_refusal(code: u16) -> bool {
    known_refusal(code) && !matches!(code, 15..=17)
}

pub(crate) fn reply_attributes(
    buffer: &[u8],
    version: u32,
    correlation: u32,
    limits: WireLimits,
) -> Result<AttributesReply> {
    let view = file_frame(buffer, correlation, limits)?;
    let template = view.expose_template();
    let mut points = view.parameters()?;
    match view.header().request_id() {
        RETURN_CODE_REPLY if template.len() == 4 && template[..2] == [0, 0] => {
            let code = u16::from_be_bytes([template[2], template[3]]);
            if code == 0 || points.next().is_some() {
                return Err(Error::new(E::UnexpectedReply));
            }
            Ok(AttributesReply::Refused(code))
        }
        ATTRIBUTES_REPLY if template.len() == ATTRIBUTES_TEMPLATE && template[..2] == [0, 0] => {
            let value = points
                .next()
                .ok_or_else(|| Error::new(E::MissingParameter))?;
            if value.code_point() != CP_CCSIDS || points.next().is_some() {
                return Err(Error::new(E::UnexpectedReply));
            }
            let maximum_block =
                u32::from_be_bytes(template[6..10].try_into().expect("File template"));
            let flags = u16::from_be_bytes([template[4], template[5]]);
            if maximum_block == 0 || flags & !USE_GMT_AND_PC_PATTERNS != 0 {
                return Err(Error::new(E::UnsupportedLevel));
            }
            let raw = value.expose_data();
            let selected = raw
                .first_chunk()
                .ok_or_else(|| Error::new(E::InvalidLength))?;
            if !raw.len().is_multiple_of(2) {
                return Err(Error::new(E::InvalidLength));
            }
            let path_ccsid = u16::from_be_bytes(*selected);
            if !offer(version).1.contains(&path_ccsid)
                || !StrictCodec::new(u32::from(path_ccsid)).is_ok_and(|codec| codec.is_utf16())
            {
                return Err(Error::new(E::UnsupportedLevel));
            }
            Ok(AttributesReply::Selected(Attributes {
                level: u16::from_be_bytes([template[2], template[3]]),
                path_ccsid,
                maximum_block,
            }))
        }
        _ => Err(Error::new(E::UnexpectedReply)),
    }
}

/// Generic File statuses carry only the chain indicator and a return code.
fn terminal_code(template: &[u8], cps: usize) -> Result<u16> {
    if template.len() != 4 || template[..2] != [0, 0] || cps != 0 {
        return Err(Error::new(E::UnexpectedReply));
    }
    Ok(u16::from_be_bytes([template[2], template[3]]))
}
