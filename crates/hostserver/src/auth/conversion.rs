//! Numeric character facts: SignonConverter.charArrayToByteArray, observed independently in both modes.
//! ASCII runs and national aliases are protocol data; Rust's expanding uppercase applies only to UserId.
use crate::error::{Error, ErrorKind};
use zeroize::Zeroizing;

pub(super) fn forward(unit: u16, uppercase: bool) -> Option<u8> {
    const PUNCTUATION: [u8; 32] = [
        90, 127, 123, 91, 108, 80, 125, 77, 93, 92, 78, 107, 96, 75, 97, 240, 241, 242, 243, 244,
        245, 246, 247, 248, 249, 122, 94, 76, 126, 110, 111, 124,
    ];
    match unit {
        33..=64 => Some(PUNCTUATION[usize::from(unit - 33)]),
        65..=73 => Some(193 + (unit - 65) as u8),
        74..=82 => Some(209 + (unit - 74) as u8),
        83..=90 => Some(226 + (unit - 83) as u8),
        95 => Some(109),
        97..=122 if uppercase => forward(unit - 32, false),
        97..=105 => Some(129 + (unit - 97) as u8),
        106..=114 => Some(145 + (unit - 106) as u8),
        115..=122 => Some(162 + (unit - 115) as u8),
        163 | 196 | 198 | 209 => Some(123),
        165 | 197 | 304 => Some(91),
        167 | 208 | 214 | 216 | 350 => Some(124),
        224 if !uppercase => Some(124),
        228 | 230 | 241 if uppercase => Some(123),
        229 if uppercase => Some(91),
        240 | 246 | 248 | 351 if uppercase => Some(124),
        305 if uppercase => Some(201),
        383 if uppercase => Some(226),
        _ => None,
    }
}

/// Fixed byte preparation has no replacement path; caller chooses the domain-specific failure.
pub(super) fn padded(
    units: &[u16],
    uppercase: bool,
    kind: ErrorKind,
) -> Result<Zeroizing<[u8; 10]>, Error> {
    if units.len() > 10 {
        return Err(Error::new(kind));
    }
    let mut bytes = Zeroizing::new([0x40; 10]);
    for (&unit, target) in units.iter().zip(bytes.iter_mut()) {
        *target = forward(unit, uppercase).ok_or(Error::new(kind))?;
    }
    Ok(bytes)
}

/// SHA-1 uses the restricted wire reverse, rather than the original national alias Unicode value.
pub(super) fn canonical_user(wire: &[u8; 10]) -> Result<Zeroizing<[u8; 20]>, Error> {
    let mut bytes = Zeroizing::new([0; 20]);
    for (index, &value) in wire.iter().enumerate() {
        let unit = match value {
            0x40 => 32,
            0x5b => 36,
            0x6d => 95,
            0x7b => 35,
            0x7c => 64,
            0xc1..=0xc9 => value - 0xc1 + 65,
            0xd1..=0xd9 => value - 0xd1 + 74,
            0xe2..=0xe9 => value - 0xe2 + 83,
            0xf0..=0xf9 => value - 0xf0 + 48,
            _ => return Err(Error::new(ErrorKind::InvalidUserId)),
        };
        bytes[index * 2 + 1] = unit;
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn both_raw_conversion_modes_match_every_bmp_unit() {
        let rows: Value =
            serde_json::from_str(include_str!("../../tests/data/acs-credential-units.json"))
                .unwrap();
        for row in rows.as_array().unwrap() {
            let uppercase = row["uppercase"].as_bool().unwrap();
            let mut expected = vec![None; 65536];
            for pair in row["accepted"].as_array().unwrap() {
                let unit = pair[0].as_u64().unwrap() as usize;
                expected[unit] = Some(u8::try_from(pair[1].as_u64().unwrap()).unwrap());
            }
            let mut accepted = 0;
            for (unit, expected) in expected.into_iter().enumerate() {
                let actual = forward(unit as u16, uppercase);
                assert_eq!(actual, expected, "unit={unit} uppercase={uppercase}");
                accepted += usize::from(actual.is_some());
            }
            assert_eq!(accepted, if uppercase { 107 } else { 98 });
            assert_eq!(65536 - accepted, row["rejected"].as_u64().unwrap() as usize);
        }
    }

    #[test]
    fn sha1_reverse_matches_source_values_and_rejects_unobserved_bytes() {
        let source: Value =
            serde_json::from_str(include_str!("../../tests/data/acs-user-preparation.json"))
                .unwrap();
        let mut expected = [None; 256];
        for row in source["accepted"].as_array().unwrap() {
            if let Some(units) = row["sha1_canonical_units"].as_array() {
                for (byte, unit) in row["wire_bytes"].as_array().unwrap().iter().zip(units) {
                    let index = usize::try_from(byte.as_u64().unwrap()).unwrap();
                    let unit = u16::try_from(unit.as_u64().unwrap()).unwrap();
                    if let Some(previous) = expected[index] {
                        assert_eq!(previous, unit);
                    }
                    expected[index] = Some(unit);
                }
            }
        }
        assert_eq!(expected.iter().flatten().count(), 41);
        for value in 0u8..=255 {
            let result = canonical_user(&[value; 10]);
            if let Some(unit) = expected[usize::from(value)] {
                let actual = result.expect("observed canonical value must decode");
                let pair = unit.to_be_bytes();
                assert!(
                    actual.as_chunks::<2>().0.iter().all(|p| *p == pair),
                    "reverse byte index={value}"
                );
            } else {
                assert_eq!(
                    result.expect_err("unknown byte must be rejected").kind(),
                    ErrorKind::InvalidUserId
                );
            }
        }
    }
}
