//! DQRequestAttributes and DQCommonReply define these fixed fields (DTAQ F2).
use super::*;
use crate::data_queue::{
    DataQueueAttributes, DataQueueOrder, DataQueueRefusal, MAX_ENTRY_BYTES, MAX_KEY_BYTES,
};

const ATTRIBUTES: u16 = 0x0001;
const ATTRIBUTES_REPLY: u16 = 0x8001;
const DIAGNOSTIC: u16 = 0x5000;

pub(crate) struct CommonStatus {
    pub(crate) return_code: u16,
    pub(crate) refusal: Option<DataQueueRefusal>,
    pub(crate) has_diagnostic: bool,
}

pub(crate) fn request(
    target: &DataQueueName,
    codec: StrictCodec,
    limits: WireLimits,
) -> Result<Request> {
    let name = target_fields(target, codec)?;
    Request::new(ATTRIBUTES, &*name, &[], limits)
}

pub(crate) fn attributes_reply(view: FrameView<'_>) -> Result<DataQueueAttributes> {
    let fixed = view.expose_template();
    if view.header().request_id() != ATTRIBUTES_REPLY
        || fixed.len() < 61
        || view.parameters()?.len() != 0
    {
        return Err(Error::new(E::UnexpectedReply));
    }
    let maximum_entry_bytes =
        u32::from_be_bytes(fixed[2..6].try_into().expect("admitted attribute template"));
    if !(1..=MAX_ENTRY_BYTES as u32).contains(&maximum_entry_bytes) {
        return Err(Error::new(E::InvalidField));
    }
    let key_bytes = u16::from_be_bytes([fixed[8], fixed[9]]);
    let order = match (fixed[7] & 0xf, key_bytes) {
        (0, 0) => DataQueueOrder::Fifo,
        (1, 0) => DataQueueOrder::Lifo,
        (2, n) if (1..=MAX_KEY_BYTES as u16).contains(&n) => DataQueueOrder::Keyed { key_bytes: n },
        _ => return Err(Error::new(E::InvalidField)),
    };
    Ok(DataQueueAttributes {
        order,
        maximum_entry_bytes,
        saves_sender: ebcdic_flag(fixed[6])?,
        forces_storage: ebcdic_flag(fixed[10])?,
        description: Zeroizing::new(fixed[11..61].try_into().expect("admitted description")),
    })
}

fn ebcdic_flag(value: u8) -> Result<bool> {
    match value {
        0xf0 => Ok(false),
        0xf1 => Ok(true),
        _ => Err(Error::new(E::InvalidField)),
    }
}

/// Admit the entire diagnostic region before interpreting a refusal or restoring a socket.
pub(crate) fn common_status(
    view: FrameView<'_>,
    codec: StrictCodec,
    expected_keyed: Option<bool>,
) -> Result<CommonStatus> {
    let fixed = view.expose_template();
    if view.header().request_id() != COMMON_REPLY || fixed.len() != 2 {
        return Err(Error::new(E::UnexpectedReply));
    }
    let return_code = u16::from_be_bytes([fixed[0], fixed[1]]);
    let mut cps = view.parameters()?;
    let diagnostic = if let Some(param) = cps.next() {
        let bytes = param.expose_data();
        if param.code_point() != DIAGNOSTIC || cps.next().is_some() || bytes.len() < 7 {
            return Err(Error::new(E::InvalidDiagnostic));
        }
        Some(bytes)
    } else {
        None
    };
    let refusal = match return_code {
        0xf001 => diagnostic.and_then(|bytes| cpf_reason(codec, bytes, expected_keyed)),
        0xf004 => Some(DataQueueRefusal::QueueDestroyed),
        0xf005 => Some(DataQueueRefusal::UnsupportedLength),
        0xf009 => Some(DataQueueRefusal::ExitRejected),
        0xf00a => Some(DataQueueRefusal::ExitAuthority),
        0xf00b => Some(DataQueueRefusal::ExitNotFound),
        0xf00e => Some(DataQueueRefusal::InvalidExitNumber),
        _ => None,
    };
    Ok(CommonStatus {
        return_code,
        refusal,
        has_diagnostic: diagnostic.is_some(),
    })
}

fn cpf_reason(
    codec: StrictCodec,
    diagnostic: &[u8],
    expected_keyed: Option<bool>,
) -> Option<DataQueueRefusal> {
    let mut id = Zeroizing::new([0_u8; 7]);
    if codec.decode_into(&diagnostic[..7], &mut *id).ok()? != id.len() {
        return None;
    }
    match &*id {
        b"CPF9810" => Some(DataQueueRefusal::LibraryNotFound),
        b"CPF9801" | b"CPF2105" => Some(DataQueueRefusal::QueueNotFound),
        b"CPF9802" | b"CPF2189" | b"CPF9820" | b"CPF2182" => Some(DataQueueRefusal::Authority),
        b"CPF9870" => Some(DataQueueRefusal::AlreadyExists),
        // ACS BaseDataQueueImplRemote::buildException binds this CPF to the requested key mode.
        b"CPF9502" if expected_keyed == Some(true) => Some(DataQueueRefusal::QueueTypeMismatch),
        b"CPF9506" if expected_keyed == Some(false) => Some(DataQueueRefusal::QueueTypeMismatch),
        _ => None,
    }
}
