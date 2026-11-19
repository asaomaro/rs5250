//! The Data Queue exchange uses ACS DQDataStream and the fixed normal reply observed in F1.
use super::{DataQueueName, DataQueueRelease};
use crate::{
    error::{Error, ErrorKind as E},
    limits::WireLimits,
    secret::SecretBytes,
    wire::{FrameView, HeaderFields, encode_frame_into, encoded_frame_len},
};
use ts5250_ebcdic::strict::StrictCodec;
use zeroize::Zeroizing;

pub(crate) mod attributes;
pub(crate) mod entry;
pub(crate) mod mutation;

pub(crate) const COMMON_REPLY: u16 = 0x8002;
pub(crate) const FRAME_CAP: usize = 64 * 1024;
pub(crate) const CP_CAP: u16 = 2;
pub(crate) const EXCHANGE_REPLY_BYTES: usize = 20 + 10;
const SERVER_ID: u16 = 0xe007;

type Result<T> = std::result::Result<T, Error>;

pub(crate) struct Request(Zeroizing<Vec<u8>>);
impl Request {
    fn new(id: u16, fixed: &[u8], parameters: &[(u16, &[u8])], limits: WireLimits) -> Result<Self> {
        let len = encoded_frame_len(fixed, parameters, limits)?;
        let mut bytes = Zeroizing::new(Vec::new());
        bytes
            .try_reserve_exact(len)
            .map_err(|_| Error::new(E::AllocationFailed))?;
        bytes.resize(len, 0);
        encode_frame_into(
            HeaderFields {
                attributes: 0,
                server_id: SERVER_ID,
                instance: 0,
                correlation: 0,
                request_id: id,
            },
            fixed,
            parameters,
            &mut bytes,
            limits,
        )?;
        Ok(Self(bytes))
    }

    /// The framed owner sets correlation after the request's local size admission.
    pub(crate) fn bind(mut self, correlation: u32) -> SecretBytes {
        self.0[12..16].copy_from_slice(&correlation.to_be_bytes());
        SecretBytes::new(std::mem::take(&mut *self.0))
    }
}

pub(crate) fn exchange_request(limits: WireLimits) -> Result<Request> {
    // ACS DQExchangeAttributesDataStream offers the 64 KiB client version and level 0 (DTAQ F1).
    Request::new(0, &[0, 0, 0, 1, 0, 0], &[], limits)
}

/// Check the Data Queue envelope before interpreting a stage-specific response.
pub(crate) fn frame(bytes: &[u8], correlation: u32, limits: WireLimits) -> Result<FrameView<'_>> {
    let view = FrameView::parse_exact(bytes, limits)?;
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

/// Interpret only the correlated normal exchange response and level seen in ACS (DTAQ F1).
pub(crate) fn exchange_reply(view: FrameView<'_>, codec: StrictCodec) -> Result<DataQueueRelease> {
    let fixed = view.expose_template();
    if view.header().request_id() != 0x8000
        || fixed.len() != 10
        || fixed[..2] != [0xf0, 0]
        || view.parameters()?.len() != 0
    {
        return Err(Error::new(E::UnexpectedReply));
    }
    if fixed[8..] != [0, 0] {
        return Err(Error::new(E::UnsupportedLevel));
    }
    let mut release = [0; 6];
    codec
        .decode_into(&fixed[2..8], &mut release)
        .map_err(|_| Error::new(E::InvalidField))?;
    match release {
        [
            b'V',
            ver @ b'0'..=b'9',
            b'R',
            rel @ b'0'..=b'9',
            b'M',
            modi @ b'0'..=b'9',
        ] => Ok(DataQueueRelease {
            version: ver - b'0',
            release: rel - b'0',
            modification: modi - b'0',
        }),
        _ => Err(Error::new(E::InvalidField)),
    }
}

/// A name must fit without cutting a byte sequence or losing a variant character.
fn target_fields(target: &DataQueueName, codec: StrictCodec) -> Result<Zeroizing<[u8; 20]>> {
    let mut fields = Zeroizing::new([0x40; 20]);
    for (name, destination) in [
        (target.queue().expose(), 0..10),
        (target.library().expose(), 10..20),
    ] {
        codec
            .encode_into(name, &mut fields[destination])
            .map_err(|_| Error::new(E::InvalidField))?;
    }
    Ok(fields)
}
