//! AS400ImplRemote.getPassword/generateSaltForPasswordLevel4/generatePwdTokenForPasswordLevel4/generateSha512Substitute facts.
//! 20261116-native-hostserver-auth-core D2 keeps SHA-1's wire reverse distinct from level4's normalized Unicode username.
use super::{
    conversion::canonical_user,
    credentials::{Credentials, Seed},
};
use crate::error::{Error, ErrorKind};
use sha1::{Digest, Sha1};
use sha2::{Sha256, Sha512};
use zeroize::{Zeroize, Zeroizing};

pub(super) fn output(length: usize) -> Result<Zeroizing<Vec<u8>>, Error> {
    let mut bytes = Zeroizing::new(Vec::new());
    bytes
        .try_reserve_exact(length)
        .map_err(|_| Error::new(ErrorKind::AllocationFailed))?;
    bytes.resize(length, 0);
    Ok(bytes)
}

fn password_units(credentials: &Credentials) -> Result<Zeroizing<Vec<u16>>, Error> {
    let mut units = Zeroizing::new(Vec::new());
    units
        .try_reserve_exact(128)
        .map_err(|_| Error::new(ErrorKind::AllocationFailed))?;
    units.extend(credentials.password.value.encode_utf16());
    Ok(units)
}

pub(super) fn level23(
    credentials: &Credentials,
    client: &Seed,
    server: &Seed,
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let password = &credentials.password.value;
    if password.is_empty() || password.starts_with('*') {
        return Err(Error::new(ErrorKind::InvalidPassword));
    }
    let mut units = password_units(credentials)?;
    while units
        .last()
        .is_some_and(|unit| matches!(*unit, 0 | 32 | 0x3000))
    {
        // Erase the removed slot before Vec's logical length shrinks.
        if let Some(last) = units.last_mut() {
            last.zeroize();
        }
        units.pop();
    }
    if units.is_empty() {
        return Err(Error::new(ErrorKind::InvalidPassword));
    }
    let user = canonical_user(credentials.user.expose_wire())?;
    let mut result = output(20)?;
    let mut token_hash = Sha1::new();
    token_hash.update(&user[..]);
    for unit in units.iter() {
        let mut encoded = unit.to_be_bytes();
        token_hash.update(encoded);
        encoded.zeroize();
    }
    let mut token = token_hash.finalize();
    let mut hash = Sha1::new();
    hash.update(&token[..]);
    hash.update(server.expose());
    hash.update(client.expose());
    hash.update(&user[..]);
    hash.update(1u64.to_be_bytes());
    token[..].zeroize();
    let mut digest = hash.finalize();
    result.copy_from_slice(&digest);
    digest[..].zeroize();
    Ok(result)
}

/// The last-four-unit slice can split an otherwise valid scalar; only that internal salt cut is replaced.
fn salt_material(credentials: &Credentials, password: &[u16]) -> Zeroizing<[u8; 28]> {
    let mut units = Zeroizing::new([32u16; 14]);
    for (slot, unit) in units[..10]
        .iter_mut()
        .zip(credentials.user.expose_normalized().encode_utf16())
    {
        *slot = unit;
    }
    let tail = &password[password.len().saturating_sub(4)..];
    units[10..10 + tail.len()].copy_from_slice(tail);
    let mut bytes = Zeroizing::new([0u8; 28]);
    let mut at = 0;
    for scalar in char::decode_utf16(units.iter().copied()) {
        let scalar = scalar.unwrap_or(char::REPLACEMENT_CHARACTER);
        let mut encoded = [0; 2];
        for unit in scalar.encode_utf16(&mut encoded).iter() {
            let mut pair = unit.to_be_bytes();
            bytes[at..at + 2].copy_from_slice(&pair);
            pair.zeroize();
            at += 2;
        }
        encoded.zeroize();
    }
    bytes
}

pub(super) fn level4(
    credentials: &Credentials,
    client: &Seed,
    server: &Seed,
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let password = &credentials.password.value;
    if password.is_empty() || password.starts_with('*') {
        return Err(Error::new(ErrorKind::InvalidPassword));
    }
    let units = password_units(credentials)?;
    let mut result = output(64)?;
    let material = salt_material(credentials, &units);
    let mut salt = Sha256::digest(&material[..]);
    let mut token = Zeroizing::new([0u8; 64]);
    pbkdf2::pbkdf2_hmac::<Sha512>(password.as_bytes(), &salt, 10022, &mut token[..]);
    salt[..].zeroize();
    let mut user = Zeroizing::new([0u8; 20]);
    for (index, unit) in credentials
        .user
        .expose_normalized()
        .encode_utf16()
        .chain(std::iter::repeat(32))
        .take(10)
        .enumerate()
    {
        let mut pair = unit.to_be_bytes();
        user[index * 2..index * 2 + 2].copy_from_slice(&pair);
        pair.zeroize();
    }
    let mut hash = Sha512::new();
    hash.update(&token[..]);
    hash.update(server.expose());
    hash.update(client.expose());
    hash.update(&user[..]);
    hash.update(1u64.to_be_bytes());
    let mut digest = hash.finalize();
    result.copy_from_slice(&digest);
    digest[..].zeroize();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::{Password, UserId};
    use serde_json::Value;

    fn units(value: &Value) -> Vec<u16> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
            .collect()
    }
    fn bytes(value: &Value) -> Vec<u8> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
            .collect()
    }

    #[test]
    fn level4_salt_and_selected_tokens_match_independent_numeric_owners() {
        let rows: Value =
            serde_json::from_str(include_str!("../../tests/data/acs-authentication.json")).unwrap();
        let mut salts = 0;
        let mut tokens = 0;
        for (index, row) in rows.as_array().unwrap().iter().enumerate() {
            if row["level"].as_u64() != Some(4) || !row["exception"].is_null() {
                continue;
            }
            let original_user = units(&row["user_units"]);
            let user_text = String::from_utf16(&original_user).unwrap();
            let Ok(user) = UserId::new(&user_text) else {
                continue;
            };
            let password = units(&row["password_units"]);
            let text = String::from_utf16(&password).unwrap();
            let credentials = Credentials::new(user, Password::new(text).unwrap());
            let material = salt_material(&credentials, &password);
            let mut salt = Sha256::digest(&material[..]);
            assert!(salt[..] == bytes(&row["salt"]), "salt row={index}");
            salts += 1;
            if original_user == [85, 83, 69, 82] {
                let mut token = Zeroizing::new([0u8; 64]);
                pbkdf2::pbkdf2_hmac::<Sha512>(
                    credentials.password.value.as_bytes(),
                    &salt,
                    10022,
                    &mut token[..],
                );
                assert!(token[..] == bytes(&row["token"]), "token row={index}");
                tokens += 1;
            }
            salt[..].zeroize();
        }
        assert_eq!((salts, tokens), (105, 15));
    }
}
