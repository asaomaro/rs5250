//! Strict conversion contracts use independent numeric fixtures and caller-owned canary buffers, never vendor runtimes.
use serde_json::Value;
use std::{collections::BTreeMap, error::Error as _, sync::OnceLock};
use ts5250_ebcdic::strict::{StrictCodec, StrictError};

/// The existing numeric owner independently describes encode and decode directions.
fn numeric() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../../../contracts/ebcdic/fixtures.json")).unwrap()
    })
}
/// Host-server converter observations supply only the small genuine deltas, not a replacement for the Unicode tables.
fn source() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../contracts/ebcdic/acs-scalar-shift.json"
        ))
        .unwrap()
    })
}
/// Control bytes are real scalars in the SBCS component; mixed Euro is a separate measured correction.
fn scalar_delta(ccsid: u32, byte: u8) -> Option<u32> {
    if matches!(byte, 14 | 15) {
        if matches!(ccsid, 37 | 273) {
            let row = source()["sections"]["sbcs"]["observations"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["ccsid"].as_u64() == Some(u64::from(ccsid)))
                .unwrap();
            return Some(number(&row["decode_units"][usize::from(byte)][0]));
        }
        if let Some(row) = source()["sections"]["scalar"]["observations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| {
                r["ccsid"].as_u64() == Some(u64::from(ccsid))
                    && r["synthetic_scalar"].as_u64() == Some(u64::from(byte))
            })
        {
            assert_eq!(row["encoded"], serde_json::json!([byte]));
            return Some(number(&row["synthetic_scalar"]));
        }
    }
    if matches!(ccsid, 930 | 939 | 1399) && byte == 0xe1 {
        let row = source()["sections"]["scalar"]["observations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| {
                r["ccsid"].as_u64() == Some(u64::from(ccsid))
                    && r["synthetic_scalar"].as_u64() == Some(0x20ac)
            })
            .unwrap();
        assert_eq!(row["exact"], true);
        return Some(number(&row["decoded_units"][0]));
    }
    None
}
/// Read checked numeric fixture units without narrowing failures into valid expectations.
fn number(value: &Value) -> u32 {
    u32::try_from(value.as_u64().unwrap()).unwrap()
}
/// Sparse numeric assets retain defined-versus-missing membership, unlike replacement-filled decode fixtures.
fn sparse(bytes: &[u8]) -> BTreeMap<u32, u32> {
    assert!(bytes.len().is_multiple_of(8));
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|row| {
            (
                u32::from_le_bytes(row[..4].try_into().unwrap()),
                u32::from_le_bytes(row[4..].try_into().unwrap()),
            )
        })
        .collect()
}
/// Verify count, exact emit, and untouched destination suffix together; the expected bytes do not come from strict conversion.
fn encoded(codec: StrictCodec, text: &str, expected: &[u8]) {
    assert_eq!(codec.encoded_len(text).unwrap(), expected.len());
    let mut output = vec![0xa5; expected.len() + 3];
    assert_eq!(
        codec.encode_into(text, &mut output).unwrap(),
        expected.len()
    );
    assert!(output[..expected.len()] == *expected);
    assert!(output[expected.len()..].iter().all(|v| *v == 0xa5));
    if !expected.is_empty() {
        let mut short = vec![0x5a; expected.len() - 1];
        assert_eq!(
            codec.encode_into(text, &mut short),
            Err(StrictError::OutputTooSmall)
        );
        assert!(short.iter().all(|v| *v == 0x5a));
    }
}
/// Decode counts UTF8 bytes rather than scalars/UTF16 units and never requires byte-canonical re-encoding.
fn decoded(codec: StrictCodec, bytes: &[u8], expected: &str) {
    assert_eq!(codec.decoded_len(bytes).unwrap(), expected.len());
    let mut output = vec![0xa5; expected.len() + 3];
    assert_eq!(
        codec.decode_into(bytes, &mut output).unwrap(),
        expected.len()
    );
    assert!(output[..expected.len()] == *expected.as_bytes());
    assert!(output[expected.len()..].iter().all(|v| *v == 0xa5));
    if !expected.is_empty() {
        let mut short = vec![0x5a; expected.len() - 1];
        assert_eq!(
            codec.decode_into(bytes, &mut short),
            Err(StrictError::OutputTooSmall)
        );
        assert!(short.iter().all(|v| *v == 0x5a));
    }
}
/// A late malformed/unrepresentable value must not leak a valid earlier prefix to caller storage.
fn invalid(codec: StrictCodec, bytes: &[u8]) {
    assert_eq!(codec.decoded_len(bytes), Err(StrictError::InvalidText));
    let mut output = [0x5a; 128];
    assert_eq!(
        codec.decode_into(bytes, &mut output),
        Err(StrictError::InvalidText)
    );
    assert!(output.iter().all(|v| *v == 0x5a));
}
#[test]
fn utf_encodings_preserve_bom_nel_nul_and_full_scalars_without_text_normalization() {
    let text = "\u{feff}A\u{85}\0😀\u{ffff}\u{fffd}";
    for ccsid in [1208, 1200, 13488, 17584, 1202, 13490] {
        let codec = StrictCodec::new(ccsid).unwrap();
        let expected = if ccsid == 1208 {
            text.as_bytes().to_vec()
        } else {
            text.encode_utf16()
                .flat_map(|unit| {
                    if matches!(ccsid, 1202 | 13490) {
                        unit.to_le_bytes()
                    } else {
                        unit.to_be_bytes()
                    }
                })
                .collect()
        };
        encoded(codec, text, &expected);
        decoded(codec, &expected, text);
        encoded(codec, "", &[]);
        decoded(codec, &[], "");
    }
    decoded(StrictCodec::new(1200).unwrap(), &[0xff, 0xfe], "\u{fffe}");
    decoded(StrictCodec::new(1202).unwrap(), &[0xfe, 0xff], "\u{fffe}");
    encoded(
        StrictCodec::new(1200).unwrap(),
        "A😀",
        &[0, 65, 0xd8, 0x3d, 0xde, 0],
    );
    encoded(
        StrictCodec::new(1202).unwrap(),
        "A😀",
        &[65, 0, 0x3d, 0xd8, 0, 0xde],
    );
}
#[test]
fn invalid_utf_and_late_encode_failures_leave_all_output_unchanged() {
    let utf8 = StrictCodec::new(1208).unwrap();
    for bytes in [
        &[65, 0x80][..],
        &[0xc0, 0x80],
        &[0xf0, 0x9f],
        &[0xed, 0xa0, 0x80],
    ] {
        invalid(utf8, bytes);
    }
    for (ccsid, bytes) in [
        (1200, vec![0, 65, 0]),
        (1200, vec![0, 65, 0xd8, 0]),
        (1200, vec![0, 65, 0xdc, 0]),
        (1202, vec![65, 0, 0, 0xd8]),
        (1200, vec![0xd8, 0, 0, 65]),
    ] {
        invalid(StrictCodec::new(ccsid).unwrap(), &bytes);
    }
    for ccsid in [37, 273, 290, 1027] {
        let codec = StrictCodec::new(ccsid).unwrap();
        let mut output = [0xa5; 128];
        assert_eq!(codec.encoded_len("A😀"), Err(StrictError::Unmappable));
        assert_eq!(
            codec.encode_into("A😀", &mut output),
            Err(StrictError::Unmappable)
        );
        assert!(output.iter().all(|v| *v == 0xa5));
    }
}
#[test]
fn accepted_families_aliases_and_fixed_errors_are_explicit() {
    for ccsid in [
        37, 273, 290, 1027, 930, 5026, 939, 931, 5035, 1399, 16684, 300, 1208, 1200, 13488, 17584,
        1202, 13490,
    ] {
        assert!(StrictCodec::new(ccsid).is_ok());
    }
    for ccsid in [0, 819, 850, 437, 1252, 5348, 932, 943, u32::MAX] {
        assert_eq!(
            StrictCodec::new(ccsid).unwrap_err(),
            StrictError::Unsupported
        );
    }
    for (alias, canonical) in [(5026, 930), (931, 939), (5035, 939)] {
        let a = StrictCodec::new(alias).unwrap();
        let b = StrictCodec::new(canonical).unwrap();
        let mut x = [0; 64];
        let mut y = [0; 64];
        let text = "A一B\u{85}";
        let n = a.encode_into(text, &mut x).unwrap();
        assert_eq!(b.encode_into(text, &mut y).unwrap(), n);
        assert!(x[..n] == y[..n]);
    }
    for (error, display, debug) in [
        (StrictError::Unsupported, "unsupported", "Unsupported"),
        (StrictError::InvalidText, "invalid_text", "InvalidText"),
        (StrictError::Unmappable, "unmappable", "Unmappable"),
        (
            StrictError::OutputTooSmall,
            "output_too_small",
            "OutputTooSmall",
        ),
        (StrictError::Overflow, "overflow", "Overflow"),
    ] {
        assert_eq!(error.code(), display);
        assert_eq!(error.to_string(), display);
        assert_eq!(format!("{error:?}"), debug);
        assert!(error.source().is_none());
    }
}
#[test]
fn mixed_shift_boundaries_preserve_data_and_reject_incomplete_full_values() {
    for ccsid in [930, 939, 1399] {
        let codec = StrictCodec::new(ccsid).unwrap();
        encoded(codec, "A一B", &[0xc1, 0x0e, 0x45, 0x41, 0x0f, 0xc2]);
        decoded(
            codec,
            &[0x0e, 0x0f, 0x0e, 0x45, 0x41, 0x0f, 0x0e, 0x0f],
            "一",
        );
        decoded(codec, &[0x0e, 0x0f], "");
        for bytes in [
            &[0xc1, 0x0e][..],
            &[0x0e, 0x45],
            &[0x0e, 0x45, 0x41],
            &[0x0e, 0x0e, 0x0f],
        ] {
            invalid(codec, bytes);
        }
        for text in ["\u{e}", "A\u{e}"] {
            let mut output = [0xa5; 64];
            assert_eq!(
                codec.encode_into(text, &mut output),
                Err(StrictError::Unmappable)
            );
            assert!(output.iter().all(|v| *v == 0xa5));
        }
    }
    for ccsid in [37, 273] {
        let codec = StrictCodec::new(ccsid).unwrap();
        encoded(codec, "\u{e}\u{f}", &[14, 15]);
        decoded(codec, &[14, 15], "\u{e}\u{f}");
    }
    for ccsid in [16684, 300] {
        invalid(StrictCodec::new(ccsid).unwrap(), &[0x45]);
    }
}
#[test]
fn sbcs_numeric_encode_vectors_reject_best_fit_even_without_a_substitution() {
    let mut best_fit = 0;
    for (ccsid, table) in [(37, "37"), (273, "273"), (290, "930"), (1027, "939")] {
        let codec = StrictCodec::new(ccsid).unwrap();
        let data = &numeric()["tables"][table]["sbcs"];
        for row in data["encode"].as_array().unwrap() {
            let cp = number(&row[0]);
            let byte = u8::try_from(number(&row[1])).unwrap();
            let text = char::from_u32(cp).unwrap().to_string();
            if scalar_delta(ccsid, byte)
                .unwrap_or_else(|| number(&data["decode"][usize::from(byte)]))
                == cp
            {
                encoded(codec, &text, &[byte]);
            } else {
                best_fit += 1;
                assert_eq!(codec.encoded_len(&text), Err(StrictError::Unmappable));
                let mut output = [0x5a; 8];
                assert_eq!(
                    codec.encode_into(&text, &mut output),
                    Err(StrictError::Unmappable)
                );
                assert!(output.iter().all(|v| *v == 0x5a));
            }
        }
    }
    assert!(best_fit > 0);
}
#[test]
fn sparse_pair_membership_drives_strict_decode_without_requiring_canonical_byte_roundtrip() {
    for (ccsid, binary) in [
        (
            930,
            include_bytes!("../src/data/ibm930-dbcs-decode.bin").as_slice(),
        ),
        (
            939,
            include_bytes!("../src/data/ibm939-dbcs-decode.bin").as_slice(),
        ),
        (
            1399,
            include_bytes!("../src/data/ibm1399-dbcs-decode.bin").as_slice(),
        ),
        (
            16684,
            include_bytes!("../src/data/ibm1399-dbcs-decode.bin").as_slice(),
        ),
        (
            300,
            include_bytes!("../src/data/ibm1399-dbcs-decode.bin").as_slice(),
        ),
    ] {
        let codec = StrictCodec::new(ccsid).unwrap();
        let pure = matches!(ccsid, 16684 | 300);
        let mut mapping = sparse(binary);
        if matches!(ccsid, 930 | 939 | 300) {
            mapping.extend(sparse(include_bytes!(
                "../src/data/ccsid300-decode-diff.bin"
            )));
        }
        for (&pair, &cp) in &mapping {
            let pair = u16::try_from(pair).unwrap().to_be_bytes();
            if !pure && pair[0] == 15 {
                continue;
            }
            let text = char::from_u32(cp).unwrap().to_string();
            let bytes = if pure {
                pair.to_vec()
            } else {
                vec![14, pair[0], pair[1], 15]
            };
            decoded(codec, &bytes, &text);
        }
        let missing = (0..=u16::MAX)
            .find(|pair| !mapping.contains_key(&u32::from(*pair)) && pair.to_be_bytes()[0] != 15)
            .unwrap()
            .to_be_bytes();
        let bytes = if pure {
            missing.to_vec()
        } else {
            vec![14, missing[0], missing[1], 15]
        };
        invalid(codec, &bytes);
    }
}

#[test]
fn sbcs_bytes_keep_controls_and_nel_but_reject_dense_replacement_positions() {
    for (ccsid, table) in [(37, "37"), (273, "273"), (290, "930"), (1027, "939")] {
        let codec = StrictCodec::new(ccsid).unwrap();
        let mapping = &numeric()["tables"][table]["sbcs"]["decode"];
        for byte in 0..=255u8 {
            let cp =
                scalar_delta(ccsid, byte).unwrap_or_else(|| number(&mapping[usize::from(byte)]));
            if cp == 0xfffd {
                invalid(codec, &[byte]);
            } else {
                decoded(codec, &[byte], &char::from_u32(cp).unwrap().to_string());
            }
        }
    }
    let codec = StrictCodec::new(37).unwrap();
    encoded(codec, "A\u{85}B", &[0xc1, 0x15, 0xc2]);
    decoded(codec, &[0xc1, 0x15, 0xc2], "A\u{85}B");
    let lower = ts5250_ebcdic::codec_for_ccsid(37)
        .unwrap()
        .encode(&[0x0110]);
    assert_eq!(lower.substituted, 0);
    assert!(lower.bytes == [0xac]);
    assert_eq!(codec.encoded_len("\u{110}"), Err(StrictError::Unmappable));
}

/// Encode direction is checked against its own numeric table and then the independent decode direction, including non-bijective mappings.
#[test]
fn dbcs_encode_vectors_require_unicode_roundtrip_with_existing_sbcs_preference() {
    let mut accepted = 0;
    let mut refused = 0;
    for (ccsid, table) in [
        (930, "930"),
        (939, "939"),
        (1399, "1399"),
        (16684, "1399"),
        (300, "1399"),
    ] {
        let codec = StrictCodec::new(ccsid).unwrap();
        let pure = matches!(ccsid, 16684 | 300);
        let decode_bytes = match ccsid {
            930 => include_bytes!("../src/data/ibm930-dbcs-decode.bin").as_slice(),
            939 => include_bytes!("../src/data/ibm939-dbcs-decode.bin").as_slice(),
            _ => include_bytes!("../src/data/ibm1399-dbcs-decode.bin").as_slice(),
        };
        let mut pairs = sparse(decode_bytes);
        if matches!(ccsid, 930 | 939 | 300) {
            pairs.extend(sparse(include_bytes!(
                "../src/data/ccsid300-decode-diff.bin"
            )));
        }
        let sbcs = &numeric()["tables"][table]["sbcs"];
        let mut single: BTreeMap<u32, u8> = sbcs["encode"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (number(&row[0]), u8::try_from(number(&row[1])).unwrap()))
            .collect();
        if !pure {
            for byte in [14, 15, 0xe1] {
                if let Some(cp) = scalar_delta(ccsid, byte) {
                    single.insert(cp, byte);
                }
            }
        }
        let mut encode: BTreeMap<u32, u16> = numeric()["tables"][table]["dbcs"]["encode"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (number(&row[0]), u16::try_from(number(&row[1])).unwrap()))
            .collect();
        if ccsid == 300 {
            for (&cp, &pair) in &sparse(include_bytes!("../src/data/ccsid300-encode-diff.bin")) {
                encode.insert(cp, u16::try_from(pair).unwrap());
            }
        }
        for (cp, pair) in encode {
            let text = char::from_u32(cp).unwrap().to_string();
            let pair = pair.to_be_bytes();
            let expected = if !pure && single.contains_key(&cp) {
                let byte = single[&cp];
                if byte != 14
                    && scalar_delta(ccsid, byte)
                        .unwrap_or_else(|| number(&sbcs["decode"][usize::from(byte)]))
                        == cp
                {
                    Some(vec![byte])
                } else {
                    None
                }
            } else if (pure || pair[0] != 15)
                && pairs.get(&u32::from(u16::from_be_bytes(pair))) == Some(&cp)
            {
                Some(if pure {
                    pair.to_vec()
                } else {
                    vec![14, pair[0], pair[1], 15]
                })
            } else {
                None
            };
            if let Some(expected) = expected {
                encoded(codec, &text, &expected);
                accepted += 1;
            } else {
                assert_eq!(codec.encoded_len(&text), Err(StrictError::Unmappable));
                refused += 1;
            }
        }
    }
    assert!(accepted > 0 && refused > 0);
}
