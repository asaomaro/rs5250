//! Source facts: SignonExchangeAttributeReq, AS400XChgRandSeedDS, SignonInfoReq,
//! AS400StrSvrDS and AS400EndJobDS (20261116-native-hostserver-auth-core F10/F11).
//! All output allocation/LL arithmetic belongs to wire::encode_frame; borrowed parameters preserve secret ownership.
use super::{CloseService, Service};
use crate::{
    auth::{AdditionalFactor, PasswordLevel, Seed, Substitute, UserId},
    error::{Error, ErrorKind},
    limits::WireLimits,
    secret::SecretBytes,
    wire::{HeaderFields, encode_frame},
};
use zeroize::Zeroizing;

/// Start each handshake with instance zero while keeping caller correlation explicit.
fn header(server_id: u16, request_id: u16, attributes: u16, correlation: u32) -> HeaderFields {
    HeaderFields {
        server_id,
        request_id,
        attributes,
        correlation,
        instance: 0,
    }
}
/// Choose the password representation from its validated level, without admitting token schemes.
fn auth_type(substitute: &Substitute) -> u8 {
    match substitute.level() {
        PasswordLevel::Level0 | PasswordLevel::Level1 => 1,
        PasswordLevel::Level2 | PasswordLevel::Level3 => 3,
        PasswordLevel::Level4 => 7,
    }
}

/// Write only bounded scratch storage; no temporary heap frame can escape a later wire-limit refusal.
fn factor_data(buffer: &mut [u8; 4100], factor: Option<&AdditionalFactor>) -> usize {
    // AdditionalFactor admits at most 4096 UTF8 bytes; the remaining four bytes carry its CCSID.
    if let Some(factor) = factor {
        let bytes = factor.expose().as_bytes();
        buffer[..4].copy_from_slice(&1208u32.to_be_bytes());
        buffer[4..4 + bytes.len()].copy_from_slice(bytes);
        4 + bytes.len()
    } else {
        0
    }
}

/// Encode sign-on attributes only; HOSTCNN's different attribute exchange is outside this typed API.
pub fn encode_signon_attributes(
    seed: Option<&Seed>,
    correlation: u32,
    limits: WireLimits,
) -> Result<SecretBytes, Error> {
    let version = 1u32.to_be_bytes();
    let client_level = 10u16.to_be_bytes();
    let mut parameters: [(u16, &[u8]); 3] = [(0x1101, &version), (0x1102, &client_level), (0, &[])];
    let count = if let Some(seed) = seed {
        parameters[2] = (0x1103, seed.expose());
        3
    } else {
        2
    };
    encode_frame(
        header(0xe009, 0x7003, 0, correlation),
        &[],
        &parameters[..count],
        limits,
    )
}

/// Encode an explicit seed; obtaining fresh entropy belongs to the future connection owner.
pub fn encode_seed_exchange(
    service: Service,
    seed: &Seed,
    correlation: u32,
    limits: WireLimits,
) -> Result<SecretBytes, Error> {
    encode_frame(
        header(service.server_id(), 0x7001, 0x0300, correlation),
        seed.expose(),
        &[],
        limits,
    )
}

/// Refuse an additional factor that the negotiated sign-on server level cannot carry.
pub fn encode_signon(
    user: &UserId,
    substitute: &Substitute,
    server_level: u16,
    factor: Option<&AdditionalFactor>,
    correlation: u32,
    limits: WireLimits,
) -> Result<SecretBytes, Error> {
    if factor.is_some() && server_level < 18 {
        return Err(Error::new(ErrorKind::UnsupportedFactor));
    }
    let client_ccsid = 1200u32.to_be_bytes();
    let return_errors = [1];
    let template = [auth_type(substitute)];
    let mut factor_buffer = Zeroizing::new([0u8; 4100]);
    let factor_length = factor_data(&mut factor_buffer, factor);
    let mut parameters: [(u16, &[u8]); 5] = [
        (0x1113, &client_ccsid),
        (0x1105, substitute.expose()),
        (0x1104, user.expose_wire()),
        (0, &[]),
        (0, &[]),
    ];
    let mut count = 3;
    if server_level >= 5 {
        parameters[count] = (0x1128, &return_errors);
        count += 1;
    }
    if factor.is_some() {
        parameters[count] = (0x112f, &factor_buffer[..factor_length]);
        count += 1;
    }
    encode_frame(
        header(0xe009, 0x7004, 0, correlation),
        &template,
        &parameters[..count],
        limits,
    )
}

/// Additional-factor support is caller-supplied negotiated knowledge, never guessed from a service identifier.
pub fn encode_start_service(
    service: Service,
    user: &UserId,
    substitute: &Substitute,
    factor: Option<&AdditionalFactor>,
    additional_factor_supported: Option<bool>,
    correlation: u32,
    limits: WireLimits,
) -> Result<SecretBytes, Error> {
    if factor.is_some() && additional_factor_supported != Some(true) {
        return Err(Error::new(ErrorKind::UnsupportedFactor));
    }
    let template = [auth_type(substitute), 1];
    let mut factor_buffer = Zeroizing::new([0u8; 4100]);
    let factor_length = factor_data(&mut factor_buffer, factor);
    let mut parameters: [(u16, &[u8]); 3] = [
        (0x1105, substitute.expose()),
        (0x1104, user.expose_wire()),
        (0, &[]),
    ];
    let count = if factor.is_some() {
        parameters[2] = (0x112f, &factor_buffer[..factor_length]);
        3
    } else {
        2
    };
    encode_frame(
        header(service.server_id(), 0x7002, 0x0200, correlation),
        &template,
        &parameters[..count],
        limits,
    )
}

/// Encode one of the four confirmed close contracts, without treating socket closure as a synthetic request.
pub fn encode_close(
    service: CloseService,
    correlation: u32,
    limits: WireLimits,
) -> Result<SecretBytes, Error> {
    let (request, template): (u16, &[u8]) = match service {
        CloseService::Central => (0x1400, &[]),
        CloseService::Database => (0x1fff, &[0; 20]),
        CloseService::Command => (0x1004, &[]),
        CloseService::Signon => (0x7006, &[]),
    };
    encode_frame(
        header(service.server_id(), request, 0, correlation),
        template,
        &[],
        limits,
    )
}
