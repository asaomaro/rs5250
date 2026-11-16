//! Host-server converter observations are a narrow oracle; they do not claim HOD display or all DBCS table parity.
use serde_json::Value;
use std::sync::OnceLock;
use ts5250_ebcdic::{
    codec_for_ccsid,
    strict::{StrictCodec, StrictError},
};

/// Observations have one owner, separate from the earlier Unicode mapping baseline.
fn source() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../contracts/ebcdic/acs-scalar-shift.json"
        ))
        .unwrap()
    })
}
/// Retain the complete earlier baseline to distinguish intentional replacement visibility from genuine mapping fixes.
fn unicode() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../../../contracts/ebcdic/fixtures.json")).unwrap()
    })
}
/// Checked fixture numbers prevent malformed numeric rows becoming narrowed valid expectations.
fn number(v: &Value) -> u32 {
    u32::try_from(v.as_u64().unwrap()).unwrap()
}
/// Fixture buffers are synthetic; comparisons still avoid dumping payloads through assertion formatting.
fn units(v: &Value) -> Vec<u16> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|v| u16::try_from(number(v)).unwrap())
        .collect()
}
/// Decode into caller storage and verify both exact UTF8 count and the untouched suffix.
fn strict_decode(codec: StrictCodec, input: &[u8], expected: &[u16]) {
    let text = String::from_utf16(expected).unwrap();
    let mut out = [0xa5; 64];
    assert_eq!(codec.decoded_len(input).unwrap(), text.len());
    assert_eq!(codec.decode_into(input, &mut out).unwrap(), text.len());
    assert!(out[..text.len()] == *text.as_bytes());
    assert!(out[text.len()..].iter().all(|v| *v == 0xa5));
}
/// Failed full-value admission must not publish even a valid earlier prefix.
fn strict_invalid(codec: StrictCodec, input: &[u8]) {
    let mut out = [0xa5; 64];
    assert_eq!(codec.decoded_len(input), Err(StrictError::InvalidText));
    assert_eq!(
        codec.decode_into(input, &mut out),
        Err(StrictError::InvalidText)
    );
    assert!(out.iter().all(|v| *v == 0xa5));
}

#[test]
fn all_observed_single_bytes_keep_genuine_scalar_deltas_and_do_not_adopt_substitution_loss() {
    let (mut compared, mut visible_replacement) = (0, 0);
    for section in ["sbcs", "mixed_sbcs"] {
        for row in source()["sections"][section]["observations"]
            .as_array()
            .unwrap()
        {
            let ccsid = number(&row["ccsid"]);
            let lower = codec_for_ccsid(ccsid).unwrap();
            let strict = StrictCodec::new(ccsid).unwrap();
            let table = match ccsid {
                37 => "37",
                273 => "273",
                290 | 930 => "930",
                1027 | 939 => "939",
                1399 => "1399",
                _ => panic!("unexpected fixture CCSID"),
            };
            for byte in 0..=255u8 {
                let observed = units(&row["decode_units"][usize::from(byte)]);
                let baseline =
                    number(&unicode()["tables"][table]["sbcs"]["decode"][usize::from(byte)]);
                let corrected =
                    matches!(byte, 14 | 15) || (section == "mixed_sbcs" && byte == 0xe1);
                let loss = baseline == 0xfffd && !corrected;
                let expected = if loss {
                    assert!(observed == [26]);
                    visible_replacement += 1;
                    vec![0xfffd]
                } else {
                    observed
                };
                assert!(lower.decode(&[byte]) == expected);
                if loss || (section == "mixed_sbcs" && byte == 14) {
                    strict_invalid(strict, &[byte]);
                } else {
                    strict_decode(strict, &[byte], &expected);
                }
                compared += 1;
            }
        }
    }
    assert_eq!(compared, 1792);
    assert!(visible_replacement > 0);
}

#[test]
fn observed_scalar_encodings_are_shared_by_regular_and_strict_consumers() {
    let (mut accepted, mut rejected) = (0, 0);
    let rows = source()["sections"]["scalar"]["observations"]
        .as_array()
        .unwrap();
    assert_eq!(rows.len(), 20);
    for row in rows {
        let ccsid = number(&row["ccsid"]);
        let cp = number(&row["synthetic_scalar"]);
        let text = char::from_u32(cp).unwrap().to_string();
        let input = text.encode_utf16().collect::<Vec<_>>();
        let expected = row["encoded"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| u8::try_from(number(v)).unwrap())
            .collect::<Vec<_>>();
        let lower = codec_for_ccsid(ccsid).unwrap();
        let encoded = lower.encode(&input);
        assert!(encoded.bytes == expected);
        assert!(lower.decode(&encoded.bytes) == units(&row["decoded_units"]));
        assert_eq!(
            encoded.substituted,
            usize::from(cp == 0x20ac && matches!(ccsid, 290 | 1027))
        );
        let strict = StrictCodec::new(ccsid).unwrap();
        let mut out = [0xa5; 32];
        if row["exact"].as_bool().unwrap() {
            assert_eq!(strict.encoded_len(&text).unwrap(), expected.len());
            assert_eq!(strict.encode_into(&text, &mut out).unwrap(), expected.len());
            assert!(out[..expected.len()] == expected);
            strict_decode(strict, &expected, &input);
            accepted += 1;
        } else {
            assert_eq!(strict.encoded_len(&text), Err(StrictError::Unmappable));
            assert_eq!(
                strict.encode_into(&text, &mut out),
                Err(StrictError::Unmappable)
            );
            assert!(out.iter().all(|v| *v == 0xa5));
            rejected += 1;
        }
    }
    assert_eq!((accepted, rejected), (15, 5));
}

#[test]
fn all_observed_shift_sequences_follow_mode_dependent_dispatch() {
    let rows = source()["sections"]["shift"]["observations"]
        .as_array()
        .unwrap();
    assert_eq!(rows.len(), 48);
    let (mut accepted, mut rejected) = (0, 0);
    for row in rows {
        assert_eq!(row["accepted"], true);
        let ccsid = number(&row["ccsid"]);
        let case = number(&row["case"]);
        let input = row["synthetic_input"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| u8::try_from(number(v)).unwrap())
            .collect::<Vec<_>>();
        let expected = units(&row["decoded_units"]);
        assert!(codec_for_ccsid(ccsid).unwrap().decode(&input) == expected);
        let strict = StrictCodec::new(ccsid).unwrap();
        // These are complete, defined values. Missing terminal SI and undefined pair replacements remain native strict refusals.
        if matches!(case, 0 | 2 | 3 | 4 | 8 | 9 | 11 | 12) {
            strict_decode(strict, &input, &expected);
            accepted += 1;
        } else {
            strict_invalid(strict, &input);
            rejected += 1;
        }
    }
    assert_eq!((accepted, rejected), (24, 24));
}

#[test]
fn independent_euro_literal_si_and_dbcs_transitions_preserve_unicode_for_every_alias() {
    for ccsid in [930, 939, 1399, 5026, 931, 5035] {
        let lower = codec_for_ccsid(ccsid).unwrap();
        let strict = StrictCodec::new(ccsid).unwrap();
        let text = "€\u{f}一\u{f}€";
        let input = text.encode_utf16().collect::<Vec<_>>();
        let expected = [0xe1, 15, 14, 0x45, 0x41, 15, 15, 0xe1];
        let encoded = lower.encode(&input);
        assert_eq!(encoded.substituted, 0);
        assert!(encoded.bytes == expected);
        assert!(lower.decode(&expected) == input);
        let mut out = [0xa5; 32];
        assert_eq!(strict.encode_into(text, &mut out).unwrap(), 8);
        assert!(out[..8] == expected);
        strict_decode(strict, &expected, &input);
        assert!(lower.decode(&[15, 15]) == [15, 15]);
        assert!(lower.decode(&[14, 14, 15]) == [0xfffd]);
        assert!(lower.decode(&[14, 0x41, 0x41]) == [0x03b1]);
        strict_invalid(strict, &[14, 0x41, 0x41]);
    }
    for ccsid in [290, 1027] {
        let strict = StrictCodec::new(ccsid).unwrap();
        let mut out = [0xa5; 8];
        assert_eq!(strict.encode_into("\u{e}\u{f}", &mut out).unwrap(), 2);
        assert!(out[..2] == [14, 15]);
        strict_decode(strict, &[14, 15], &[14, 15]);
        assert_eq!(strict.encoded_len("€"), Err(StrictError::Unmappable));
    }
}
