//! AS400ImplRemote.encryptPassword/generateToken/generatePasswordSubstitute numeric facts, checked by 484 raw vectors.
//! DES is a protocol primitive here, not an encryption choice for stored application secrets.
use ::des::{
    Des,
    cipher::{BlockCipherEncrypt, KeyInit},
};
use zeroize::{Zeroize, Zeroizing};

fn encrypt(key: &[u8; 8], input: &[u8; 8]) -> Zeroizing<[u8; 8]> {
    let cipher = Des::new_from_slice(key).expect("fixed DES key width");
    let mut block = ::des::cipher::Block::<Des>::from(*input);
    cipher.encrypt_block(&mut block);
    let mut result = Zeroizing::new([0; 8]);
    result.copy_from_slice(&block);
    block[..].zeroize();
    result
}

fn password_key(bytes: &[u8; 8]) -> Zeroizing<[u8; 8]> {
    let mut masked = Zeroizing::new([0; 8]);
    for (target, &value) in masked.iter_mut().zip(bytes) {
        *target = value ^ 0x55;
    }
    let mut integer = u64::from_be_bytes(*masked);
    let result = Zeroizing::new(integer.wrapping_shl(1).to_be_bytes());
    integer.zeroize();
    result
}

fn xor(left: &[u8; 8], right: &[u8; 8]) -> Zeroizing<[u8; 8]> {
    let mut result = Zeroizing::new([0; 8]);
    for ((target, &a), &b) in result.iter_mut().zip(left).zip(right) {
        *target = a ^ b;
    }
    result
}

pub(super) fn calculate(
    user: &[u8; 10],
    user_length: usize,
    password: &[u8; 10],
    password_length: usize,
    client: &[u8; 8],
    server: &[u8; 8],
) -> Zeroizing<[u8; 8]> {
    let mut folded = Zeroizing::new([0; 8]);
    folded.copy_from_slice(&user[..8]);
    if user_length > 8 {
        for (index, value) in folded.iter_mut().enumerate() {
            *value ^= ((user[8 + index / 4] >> (6 - 2 * (index % 4))) & 3) << 6;
        }
    }
    let mut first = Zeroizing::new([0; 8]);
    first.copy_from_slice(&password[..8]);
    let mut token = encrypt(&password_key(&first), &folded);
    if password_length > 8 {
        let mut second = Zeroizing::new([0x40; 8]);
        second[..password_length - 8].copy_from_slice(&password[8..password_length]);
        let other = encrypt(&password_key(&second), &folded);
        for (value, &extra) in token.iter_mut().zip(other.iter()) {
            *value ^= extra;
        }
    }
    let sequence = [0, 0, 0, 0, 0, 0, 0, 1];
    let mut integer = u64::from_be_bytes(*server);
    let incremented = Zeroizing::new(integer.wrapping_add(1).to_be_bytes());
    integer.zeroize();
    let a = encrypt(&token, &incremented);
    let b = encrypt(&token, &xor(&a, client));
    let mut user_first = Zeroizing::new([0; 8]);
    user_first.copy_from_slice(&user[..8]);
    let c = encrypt(&token, &xor(&xor(&b, &user_first), &incremented));
    let mut user_last = Zeroizing::new([0x40; 8]);
    user_last[..2].copy_from_slice(&user[8..]);
    let d = encrypt(&token, &xor(&xor(&c, &user_last), &incremented));
    encrypt(&token, &xor(&d, &sequence))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn array<const N: usize>(value: &Value) -> [u8; N] {
        let bytes: Vec<_> = value
            .as_array()
            .unwrap()
            .iter()
            .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
            .collect();
        assert_eq!(bytes.len(), N);
        let mut result = [0; N];
        result.copy_from_slice(&bytes);
        result
    }
    #[test]
    fn all_raw_des_vectors_cover_empty_lengths_folding_and_seed_carry() {
        let rows: Value =
            serde_json::from_str(include_str!("../../tests/data/acs-des.json")).unwrap();
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 484);
        for (index, row) in rows.iter().enumerate() {
            let result = calculate(
                &array(&row["user_bytes"]),
                row["user_length"].as_u64().unwrap() as usize,
                &array(&row["password_bytes"]),
                row["password_length"].as_u64().unwrap() as usize,
                &array(&row["client_seed"]),
                &array(&row["server_seed"]),
            );
            assert!(
                *result == array::<8>(&row["substitute"]),
                "raw vector index={index}"
            );
        }
    }
}
