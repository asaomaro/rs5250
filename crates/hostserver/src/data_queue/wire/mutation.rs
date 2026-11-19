//! ACS DQWrite/Create/Clear/DeleteDataStream define these mutation layouts (DTAQ F4).
use super::{
    entry::{BODY, KEY},
    *,
};
use crate::data_queue::{
    DataQueueAuthority, DataQueueCreateOptions, DataQueueKey, DataQueueOrder, MAX_ENTRY_BYTES,
};

pub(crate) fn send_request(
    target: &DataQueueName,
    body: &[u8],
    key: Option<&DataQueueKey>,
    codec: StrictCodec,
    limits: WireLimits,
) -> Result<Request> {
    if body.len() > MAX_ENTRY_BYTES {
        return Err(Error::new(E::InvalidLength));
    }
    let mut fixed = Zeroizing::new([0_u8; 22]);
    fixed[..20].copy_from_slice(&*target_fields(target, codec)?);
    fixed[20] = flag(key.is_some());
    // An acknowledgment is required because a dispatched write can have taken effect.
    fixed[21] = 0xf1;
    if let Some(key) = key {
        Request::new(
            0x0005,
            &*fixed,
            &[(BODY, body), (KEY, key.expose())],
            limits,
        )
    } else {
        Request::new(0x0005, &*fixed, &[(BODY, body)], limits)
    }
}

pub(crate) fn create_request(
    target: &DataQueueName,
    options: DataQueueCreateOptions<'_>,
    codec: StrictCodec,
    limits: WireLimits,
) -> Result<Request> {
    let mut fixed = Zeroizing::new([0x40_u8; 80]);
    fixed[..20].copy_from_slice(&*target_fields(target, codec)?);
    fixed[20..24].copy_from_slice(&options.maximum_entry_bytes.to_be_bytes());
    fixed[24] = match options.authority {
        DataQueueAuthority::All => 0xf0,
        DataQueueAuthority::Change => 0xf1,
        DataQueueAuthority::Exclude => 0xf2,
        DataQueueAuthority::Use => 0xf3,
        DataQueueAuthority::LibraryCreateAuthority => 0xf4,
    };
    fixed[25] = flag(options.saves_sender);
    let (order, key_bytes) = match options.order {
        DataQueueOrder::Fifo => (0xf0, 0),
        DataQueueOrder::Lifo => (0xf1, 0),
        DataQueueOrder::Keyed { key_bytes } => (0xf2, key_bytes),
    };
    fixed[26] = order;
    fixed[27..29].copy_from_slice(&key_bytes.to_be_bytes());
    fixed[29] = flag(options.forces_storage);
    codec
        .encode_into(options.description, &mut fixed[30..80])
        .map_err(|_| Error::new(E::InvalidField))?;
    Request::new(0x0003, &*fixed, &[], limits)
}

pub(crate) fn clear_request(
    target: &DataQueueName,
    key: Option<&DataQueueKey>,
    codec: StrictCodec,
    limits: WireLimits,
) -> Result<Request> {
    let mut fixed = Zeroizing::new([0_u8; 21]);
    fixed[..20].copy_from_slice(&*target_fields(target, codec)?);
    fixed[20] = flag(key.is_some());
    if let Some(key) = key {
        Request::new(0x0006, &*fixed, &[(KEY, key.expose())], limits)
    } else {
        Request::new(0x0006, &*fixed, &[], limits)
    }
}

pub(crate) fn delete_request(
    target: &DataQueueName,
    codec: StrictCodec,
    limits: WireLimits,
) -> Result<Request> {
    let fixed = target_fields(target, codec)?;
    Request::new(0x0004, &*fixed, &[], limits)
}

const fn flag(on: bool) -> u8 {
    if on { 0xf1 } else { 0xf0 }
}
