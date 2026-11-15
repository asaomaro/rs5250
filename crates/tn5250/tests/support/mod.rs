//! Checked numeric parsing for independently saved wire/ACS vectors. No legacy shape adapter.
#![allow(dead_code)]
use serde_json::Value;
/// Decode a structural nonnegative integer without saturating casts or losing bits.
pub fn integer(value: &Value) -> u64 {
    if let Some(n) = value.as_u64() {
        return n;
    }
    let n = value.as_f64().expect("numeric vector field");
    assert!(
        n.is_finite()
            && (0.0..18446744073709551616.0).contains(&n)
            && n.fract() == 0.0
            && !n.is_sign_negative()
    );
    n as u64
}
/// Retain the host-size bound of a structural vector field.
pub fn size(value: &Value) -> usize {
    usize::try_from(integer(value)).unwrap()
}
/// Retain the UTF16-unit bound of a structural vector field.
pub fn word(value: &Value) -> u16 {
    u16::try_from(integer(value)).unwrap()
}
/// Retain the u8 domain before constructing input or expected wire bytes.
pub fn bytes(value: &Value) -> Vec<u8> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| u8::try_from(integer(v)).unwrap())
        .collect()
}

/// Retain a single byte domain before indexing option or wire values.
pub fn byte(value: &Value) -> u8 {
    u8::try_from(integer(value)).unwrap()
}
