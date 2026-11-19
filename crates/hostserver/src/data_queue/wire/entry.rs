//! The fixed fields and CPs follow ACS DQReadDataStream and DQReadNormalReplyDataStream (DTAQ F3).
use super::*;
use crate::data_queue::{
    DataQueueEntry, DataQueueKey, DataQueueRead, DataQueueSearch, DataQueueSelector, DataQueueWait,
    MAX_ENTRY_BYTES, MAX_KEY_BYTES,
};

const READ: u16 = 0x0002;
const READ_REPLY: u16 = 0x8003;
pub(super) const BODY: u16 = 0x5001;
pub(super) const KEY: u16 = 0x5002;

pub(crate) fn request(
    target: &DataQueueName,
    selector: DataQueueSelector<'_>,
    wait: DataQueueWait,
    peek: bool,
    codec: StrictCodec,
    limits: WireLimits,
) -> Result<Request> {
    let mut fixed = Zeroizing::new([0_u8; 28]);
    fixed[..20].copy_from_slice(&*target_fields(target, codec)?);
    fixed[20] = 0xf0;
    fixed[23..27].copy_from_slice(&wait.wire_value().to_be_bytes());
    fixed[27] = if peek { 0xf1 } else { 0xf0 };
    match selector {
        DataQueueSelector::Unkeyed => Request::new(READ, &*fixed, &[], limits),
        DataQueueSelector::Keyed { search, key } => {
            fixed[20] = 0xf1;
            let search = match search {
                DataQueueSearch::Equal => "EQ",
                DataQueueSearch::NotEqual => "NE",
                DataQueueSearch::LessThan => "LT",
                DataQueueSearch::LessOrEqual => "LE",
                DataQueueSearch::GreaterThan => "GT",
                DataQueueSearch::GreaterOrEqual => "GE",
            };
            let size = codec
                .encode_into(search, &mut fixed[21..23])
                .map_err(|_| Error::new(E::InvalidField))?;
            if size != 2 {
                return Err(Error::new(E::InvalidField));
            }
            Request::new(READ, &*fixed, &[(KEY, key.expose())], limits)
        }
    }
}

pub(crate) fn read_reply(view: FrameView<'_>, keyed: bool) -> Result<DataQueueRead> {
    let fixed = view.expose_template();
    if view.header().request_id() != READ_REPLY
        || fixed.len() != 38
        || fixed[0] != if keyed { 0xf1 } else { 0xf0 }
    {
        return Err(Error::new(E::UnexpectedReply));
    }
    let mut body = None;
    let mut key = None;
    for parameter in view.parameters()? {
        let data = parameter.expose_data();
        let slot = match parameter.code_point() {
            BODY if data.len() <= MAX_ENTRY_BYTES => &mut body,
            KEY if keyed && (1..=MAX_KEY_BYTES).contains(&data.len()) => &mut key,
            BODY | KEY => return Err(Error::new(E::InvalidField)),
            _ => return Err(Error::new(E::UnexpectedReply)),
        };
        if slot.replace(data).is_some() {
            return Err(Error::new(E::DuplicateParameter));
        }
    }
    let body = body.ok_or(Error::new(E::MissingParameter))?;
    if keyed && key.is_none() {
        return Err(Error::new(E::MissingParameter));
    }
    let key = key
        .map(|bytes| copy_secret(bytes).and_then(DataQueueKey::new))
        .transpose()?;
    // ACS treats a leading EBCDIC space in the fixed sender field as absence.
    let sender = (fixed[2] != 0x40)
        .then(|| Zeroizing::new(fixed[2..38].try_into().expect("admitted sender field")));
    Ok(DataQueueRead::Entry(DataQueueEntry {
        body: copy_secret(body)?,
        key,
        sender,
    }))
}

fn copy_secret(data: &[u8]) -> Result<SecretBytes> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(data.len())
        .map_err(|_| Error::new(E::AllocationFailed))?;
    bytes.extend_from_slice(data);
    Ok(SecretBytes::new(bytes))
}
