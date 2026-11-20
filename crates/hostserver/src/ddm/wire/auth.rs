//! ACS ClassDecoupler and DDM{EXCSAT,ACCSEC,SECCHK} define the dedicated exchange (DDM F1).
use super::*;
use crate::{
    auth::{AdditionalFactor, PasswordLevel, Seed, Substitute, UserId},
    limits::WireLimits,
    secret::SecretBytes,
};
use zeroize::Zeroizing;

const MGR_LEVELS: [(u16, u16); 23] = [
    (0x1403, 3),
    (0x1423, 3),
    (0x1405, 3),
    (0x1406, 3),
    (0x1407, 3),
    (0x1474, 5),
    (0x1458, 1),
    (0x1457, 3),
    (0x140c, 3),
    (0x1419, 3),
    (0x141e, 3),
    (0x1422, 3),
    (0x240f, 3),
    (0x1432, 3),
    (0x1433, 3),
    (0x1440, 9),
    (0x143b, 3),
    (0x2407, 3),
    (0x1463, 3),
    (0x1465, 3),
    (0x143c, 3),
    (0x147f, 4),
    (0x14a0, 4),
];
const MECHANISM: u16 = 0x11a2;
const SEED: u16 = 0x11dc;
const SEVERITY: u16 = 0x1149;
const SECURITY_STATUS: u16 = 0x11a4;

pub(crate) fn exchange_request(limits: WireLimits) -> Result<SecretBytes> {
    let mut managers = [0; 92];
    let (manager_fields, _) = managers.as_chunks_mut::<4>();
    for ((id, level), bytes) in MGR_LEVELS.into_iter().zip(manager_fields) {
        bytes[..2].copy_from_slice(&id.to_be_bytes());
        bytes[2..].copy_from_slice(&level.to_be_bytes());
    }
    // These are this client's fixed EBCDIC identifiers, outside the authenticated job identity.
    let external_name = [0xe3, 0xe2, 0xf5, 0xf2, 0xf5];
    let server_name = [0, 7, 0, 9, 0xe3, 0xe2, 0xf5];
    command(
        0x1041,
        &[
            (0x115e, &external_name),
            (0x1147, &server_name),
            (0x1404, &managers),
        ],
        limits,
    )
}

pub(crate) fn exchange_reply(body: &[u8], limits: WireLimits) -> Result<()> {
    let parameters = reply(0x1443, body, limits)?;
    for parameter in parameters {
        if parameter.code_point() == 0x1404
            && (parameter.expose_data().is_empty()
                || !parameter.expose_data().len().is_multiple_of(4))
        {
            return Err(Error::new(E::InvalidLength));
        }
    }
    Ok(())
}

pub(crate) fn seed_request(
    level: PasswordLevel,
    seed: &Seed,
    limits: WireLimits,
) -> Result<SecretBytes> {
    command(
        0x106d,
        &[
            (MECHANISM, &mechanism(level).to_be_bytes()),
            (SEED, seed.expose()),
        ],
        limits,
    )
}

pub(crate) enum SeedReply {
    Accepted(Seed),
    Refused(u8),
}

pub(crate) fn seed_reply(
    body: &[u8],
    level: PasswordLevel,
    limits: WireLimits,
) -> Result<SeedReply> {
    let mut mode = None;
    let mut seed = None;
    let mut status = None;
    for parameter in reply(0x14ac, body, limits)? {
        let data = parameter.expose_data();
        match (parameter.code_point(), data) {
            (MECHANISM, &[a, b]) => set_once(&mut mode, u16::from_be_bytes([a, b]))?,
            (SEED, _) => set_once(&mut seed, data)?,
            (SECURITY_STATUS, &[code]) => set_once(&mut status, code)?,
            _ => return Err(Error::new(E::UnexpectedReply)),
        }
    }
    if let Some(code) = status {
        if code != 0 && seed.is_none() {
            return Ok(SeedReply::Refused(code));
        }
        return Err(Error::new(E::InvalidField));
    }
    if mode != Some(mechanism(level)) {
        return Err(Error::new(E::UnsupportedLevel));
    }
    let seed: &[u8; 8] = seed
        .ok_or(Error::new(E::MissingParameter))?
        .try_into()
        .map_err(|_| Error::new(E::InvalidLength))?;
    Ok(SeedReply::Accepted(Seed::new(*seed)))
}

pub(crate) fn check_request(
    user: &UserId,
    substitute: &Substitute,
    factor: Option<&AdditionalFactor>,
    limits: WireLimits,
) -> Result<SecretBytes> {
    let mode = mechanism(substitute.level()).to_be_bytes();
    let core = [
        (MECHANISM, mode.as_slice()),
        (0x11a0, user.expose_wire().as_slice()),
        (0x11a1, substitute.expose()),
    ];
    if let Some(factor) = factor {
        let bytes = factor.expose().as_bytes();
        let mut parameter = Zeroizing::new(allocation(8 + bytes.len())?);
        parameter.extend([0, 0, 0, 0, 4, 0xb8]);
        parameter.extend((bytes.len() as u16).to_be_bytes());
        parameter.extend_from_slice(bytes);
        command(
            0x106e,
            &[core[0], core[1], core[2], (0xd142, &parameter)],
            limits,
        )
    } else {
        command(0x106e, &core, limits)
    }
}

pub(crate) fn check_reply(body: &[u8], limits: WireLimits) -> Result<Option<u16>> {
    let mut severity = None;
    let mut status = None;
    for parameter in reply(0x1219, body, limits)? {
        match (parameter.code_point(), parameter.expose_data()) {
            (SEVERITY, &[a, b]) => set_once(&mut severity, u16::from_be_bytes([a, b]))?,
            (SECURITY_STATUS, &[code]) => set_once(&mut status, u16::from(code))?,
            _ => return Err(Error::new(E::UnexpectedReply)),
        }
    }
    let severity = severity.ok_or(Error::new(E::MissingParameter))?;
    let status = status.ok_or(Error::new(E::MissingParameter))?;
    Ok((status != 0 || severity != 0).then_some(if status != 0 { status } else { severity }))
}

fn mechanism(level: PasswordLevel) -> u16 {
    match level {
        PasswordLevel::Level0 | PasswordLevel::Level1 => 6,
        PasswordLevel::Level2 | PasswordLevel::Level3 | PasswordLevel::Level4 => 8,
    }
}

fn reply(code_point: u16, body: &[u8], limits: WireLimits) -> Result<DdmObjects<'_>> {
    let maximum = usize::from(limits.max_parameters());
    let mut objects = DdmObjects::parse(body, maximum)?;
    let outer = objects.next().ok_or(Error::new(E::MissingParameter))?;
    if outer.code_point() != code_point || objects.next().is_some() {
        return Err(Error::new(E::UnexpectedReply));
    }
    DdmObjects::parse(outer.expose_data(), maximum)
}

fn set_once<T>(slot: &mut Option<T>, value: T) -> Result<()> {
    if slot.replace(value).is_some() {
        return Err(Error::new(E::DuplicateParameter));
    }
    Ok(())
}

fn allocation(length: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|_| Error::new(E::AllocationFailed))?;
    Ok(bytes)
}

fn command(code_point: u16, fields: &[(u16, &[u8])], limits: WireLimits) -> Result<SecretBytes> {
    let mut length = 4_usize;
    if fields.len() > usize::from(limits.max_parameters()) {
        return Err(Error::new(E::ParameterLimit));
    }
    for (_, bytes) in fields {
        length = length
            .checked_add(4)
            .and_then(|remaining| remaining.checked_add(bytes.len()))
            .ok_or(Error::new(E::FrameLimit))?;
    }
    let header = DssHeader::encode(DssKind::Request, 0, length, false)?;
    let total = DSS_HEADER_BYTES + length;
    if total > limits.max_frame_bytes() {
        return Err(Error::new(E::FrameLimit));
    }
    let mut frame = Zeroizing::new(allocation(total)?);
    frame.extend(header);
    frame.extend((length as u16).to_be_bytes());
    frame.extend(code_point.to_be_bytes());
    for (parameter, data) in fields {
        frame.extend(((data.len() + 4) as u16).to_be_bytes());
        frame.extend(parameter.to_be_bytes());
        frame.extend_from_slice(data);
    }
    Ok(SecretBytes::new(std::mem::take(&mut *frame)))
}
