//! Native charset contracts (20261115-native-fresh-install D2/D7/research F4-F9).
//! Only numeric EBCDIC mapping data are reused; Node text outcomes/API shapes are not expectations.
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    sync::OnceLock,
};
use ts5250_ebcdic::{
    CodecErrorKind, LineEnding, TEXT_CCSIDS, can_decode_ccsid, can_encode_ccsid, ccsid_label,
    codec_for_ccsid, decode_ccsid_text, encode_ccsid_text, is_ebcdic_ccsid,
    is_katakana_290_invalid_char, is_katakana_ccsid, is_pure_dbcs_ccsid, katakana_char, latin_char,
    pure_dbcs_codec_for_ccsid,
};

/// Numeric tables/pair vectors were independently confirmed before this work; unrelated observations are unused.
fn numeric_data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../../../contracts/ebcdic/fixtures.json")).unwrap()
    })
}

/// Only the measured genuine scalar deltas supersede the existing full Unicode baseline.
fn scalar_source() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../contracts/ebcdic/acs-scalar-shift.json"
        ))
        .unwrap()
    })
}
/// Plain SBCS controls have a direct source byte result, independent of the raw display reinterpretation helpers.
fn source_control(ccsid: u32, byte: u8) -> Option<u32> {
    if !matches!(byte, 14 | 15) {
        return None;
    }
    let row = scalar_source()["sections"]["sbcs"]["observations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["ccsid"].as_u64() == Some(u64::from(ccsid)))
        .unwrap();
    Some(point(&row["decode_units"][usize::from(byte)][0]))
}
/// Checked conversion preserves the byte domain of saved numeric vectors.
fn byte(value: &Value) -> u8 {
    u8::try_from(value.as_u64().unwrap()).unwrap()
}
/// Checked conversion preserves the Unicode scalar domain of numeric mappings.
fn point(value: &Value) -> u32 {
    u32::try_from(value.as_u64().unwrap()).unwrap()
}
/// Scalars become full UTF16 without truncating supplementary characters.
fn scalar(cp: u32) -> Vec<u16> {
    char::from_u32(cp)
        .unwrap()
        .encode_utf16(&mut [0; 2])
        .to_vec()
}
/// Only lower protocol Codec/kana tests use raw UTF16 units; saving text uses &str directly.
fn u(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn regular_and_pure_factories_support_protocol_ccsids_and_reject_wrong_families() {
    for (requested, canonical, dbcs) in [
        (37, 37, false),
        (273, 273, false),
        (290, 290, false),
        (1027, 1027, false),
        (930, 930, true),
        (5026, 930, true),
        (939, 939, true),
        (931, 939, true),
        (5035, 939, true),
        (1399, 1399, true),
    ] {
        let codec = codec_for_ccsid(requested).unwrap();
        assert_eq!(codec.ccsid(), canonical);
        assert_eq!(codec.is_dbcs(), dbcs);
        assert!(is_ebcdic_ccsid(requested));
    }
    for ccsid in [16684, 300] {
        assert!(is_pure_dbcs_ccsid(ccsid));
        let codec = pure_dbcs_codec_for_ccsid(ccsid).unwrap();
        assert_eq!(codec.ccsid(), ccsid);
        assert!(codec.is_dbcs());
        assert_eq!(
            codec_for_ccsid(ccsid).unwrap_err().kind,
            CodecErrorKind::UnsupportedCcsid
        );
    }
    for ccsid in [0, 37, 930, 939, 1399, 1208, u32::MAX] {
        assert!(!is_pure_dbcs_ccsid(ccsid));
        let error = pure_dbcs_codec_for_ccsid(ccsid).unwrap_err();
        assert_eq!(error.kind, CodecErrorKind::UnsupportedPureDbcsCcsid);
        assert_eq!(error.ccsid, ccsid);
    }
    for ccsid in [0, 932, 943, 819, u32::MAX] {
        let error = codec_for_ccsid(ccsid).unwrap_err();
        assert_eq!(error.kind, CodecErrorKind::UnsupportedCcsid);
        assert_eq!(error.ccsid, ccsid);
    }
}

#[test]
fn sbcs_numeric_decode_and_encode_maps_are_preserved() {
    for (ccsid, table) in [(37, "37"), (273, "273"), (290, "930"), (1027, "939")] {
        let codec = codec_for_ccsid(ccsid).unwrap();
        let data = &numeric_data()["tables"][table]["sbcs"];
        for value in 0..=255u8 {
            let cp = source_control(ccsid, value)
                .unwrap_or_else(|| point(&data["decode"][usize::from(value)]));
            assert_eq!(codec.decode_byte(value), cp, "{ccsid} {value:02X}");
            assert_eq!(codec.decode(&[value]), scalar(cp));
        }
        for entry in data["encode"].as_array().unwrap() {
            let encoded = codec.encode(&scalar(point(&entry[0])));
            assert_eq!(encoded.bytes, [byte(&entry[1])]);
            assert_eq!(encoded.substituted, 0);
        }
        assert_eq!(codec.decode_dbcs_pair(0x42, 0x60), None);
        assert_eq!(codec.encode_dbcs_char(0x6f22), None);
    }
}

#[test]
fn every_dbcs_pair_uses_full_scalar_mapping_and_independent_encode_tables() {
    for (ccsid, pure, name) in [
        (930, false, "codec:930"),
        (939, false, "codec:939"),
        (1399, false, "codec:1399"),
        (16684, true, "pure:16684"),
        (300, true, "pure:300"),
    ] {
        let codec = if pure {
            pure_dbcs_codec_for_ccsid(ccsid)
        } else {
            codec_for_ccsid(ccsid)
        }
        .unwrap();
        let pairs = &numeric_data()["codecs"][name]["decode_pairs"];
        for pair in 0..=u16::MAX {
            let [first, second] = pair.to_be_bytes();
            let expected = point(&pairs[usize::from(pair)]);
            assert_eq!(
                codec.decode_dbcs_pair(first, second),
                Some(expected),
                "{name} {pair:04X}"
            );
            if pure {
                assert_eq!(codec.decode(&[first, second]), scalar(expected));
            }
        }
        let table = match ccsid {
            930 => "930",
            939 => "939",
            _ => "1399",
        };
        let mut expected: BTreeMap<u32, u16> = numeric_data()["tables"][table]["dbcs"]["encode"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    point(&row[0]),
                    u16::try_from(row[1].as_u64().unwrap()).unwrap(),
                )
            })
            .collect();
        if ccsid == 300 {
            for row in numeric_data()["ccsid300_differences"]["encode"]
                .as_array()
                .unwrap()
            {
                expected.insert(
                    point(&row[0]),
                    u16::try_from(row[1].as_u64().unwrap()).unwrap(),
                );
            }
        }
        for (cp, pair) in expected {
            assert_eq!(codec.encode_dbcs_char(cp), Some(pair), "{name} U+{cp:X}");
        }
    }
}

#[test]
fn supplementary_dbcs_characters_roundtrip_without_unit_truncation() {
    for row in numeric_data()["supplementary_differences"]
        .as_array()
        .unwrap()
    {
        let cp = point(&row["code_point"]);
        assert!(cp > 0xffff);
        let units = scalar(cp);
        let pair = u16::try_from(row["pair"].as_u64().unwrap())
            .unwrap()
            .to_be_bytes();
        for codec in [
            codec_for_ccsid(1399).unwrap(),
            pure_dbcs_codec_for_ccsid(16684).unwrap(),
            pure_dbcs_codec_for_ccsid(300).unwrap(),
        ] {
            let input = if codec.ccsid() == 1399 {
                vec![0x0e, pair[0], pair[1], 0x0f]
            } else {
                pair.to_vec()
            };
            assert_eq!(codec.decode(&input), units);
            let encoded = codec.encode(&units);
            assert_eq!(encoded.bytes, input);
            assert_eq!(encoded.substituted, 0);
        }
        assert_eq!(
            decode_ccsid_text(1399, &[0x0e, pair[0], pair[1], 0x0f])
                .unwrap()
                .text,
            char::from_u32(cp).unwrap().to_string()
        );
    }
}

#[test]
fn mixed_shift_state_and_incomplete_pairs_preserve_processed_text() {
    for ccsid in [930, 939, 1399] {
        let codec = codec_for_ccsid(ccsid).unwrap();
        let pair = codec.encode_dbcs_char(0x6f22).unwrap().to_be_bytes();
        let expected = [u("A"), scalar(0x6f22), u("B")].concat();
        let encoded = codec.encode(&expected);
        assert_eq!(encoded.bytes, [0xc1, 0x0e, pair[0], pair[1], 0x0f, 0xc2]);
        assert_eq!(encoded.substituted, 0);
        assert_eq!(
            codec.decode(&[0xc1, 0x0e, pair[0], pair[1], 0x0f, 0xc2]),
            expected
        );
        // A trailing lead byte is visible replacement data, never silently discarded.
        assert_eq!(
            codec.decode(&[0xc1, 0x0e, pair[0]]),
            [u("A"), vec![0xfffd]].concat()
        );
        assert_eq!(codec.decode(&[0xc2]), u("B"));
        assert_eq!(codec.decode(&[]), Vec::<u16>::new());
    }
    for ccsid in [16684, 300] {
        let codec = pure_dbcs_codec_for_ccsid(ccsid).unwrap();
        let pair = codec.encode_dbcs_char(0x6f22).unwrap().to_be_bytes();
        assert_eq!(
            codec.decode(&[pair[0], pair[1], 0x42]),
            [scalar(0x6f22), vec![0xfffd]].concat()
        );
        assert_eq!(codec.decode(&[0x42]), [0xfffd]);
        assert!(codec.decode(&[]).is_empty());
    }
}

#[test]
fn lower_codec_counts_one_substitution_per_unmapped_scalar_or_invalid_unit() {
    let supplementary = scalar(0x10ffff);
    for ccsid in [37, 273, 290, 1027, 930, 939, 1399] {
        let codec = codec_for_ccsid(ccsid).unwrap();
        assert_eq!(codec.encode(&supplementary).bytes, [0x3f]);
        assert_eq!(codec.encode(&supplementary).substituted, 1);
        for units in [
            vec![0xd800],
            vec![0xdc00],
            vec![0xd800, 0xd800],
            vec![0xd800, 65, 0xdc00],
        ] {
            let invalid = char::decode_utf16(units.iter().copied())
                .filter(Result::is_err)
                .count();
            assert_eq!(codec.encode(&units).substituted, invalid);
        }
    }
    for ccsid in [16684, 300] {
        let codec = pure_dbcs_codec_for_ccsid(ccsid).unwrap();
        assert_eq!(codec.encode(&supplementary).bytes, [0xfe, 0xfe]);
        assert_eq!(codec.encode(&supplementary).substituted, 1);
        assert_eq!(codec.encode(&[0xdbff, 0xdfff, 0xd800]).substituted, 2);
    }
}

#[test]
fn katakana_and_latin_readings_use_distinct_sbcs_planes() {
    let kana = codec_for_ccsid(290).unwrap();
    let latin = codec_for_ccsid(1027).unwrap();
    for value in 0..=255u8 {
        // These display reinterpretation helpers intentionally remain raw Unicode tables, not host-server scalar converters.
        let kana_raw =
            point(&numeric_data()["tables"]["930"]["sbcs"]["decode"][usize::from(value)]);
        let latin_raw =
            point(&numeric_data()["tables"]["939"]["sbcs"]["decode"][usize::from(value)]);
        assert_eq!(u32::from(katakana_char(value)), kana_raw);
        assert_eq!(u32::from(latin_char(value)), latin_raw);
        assert_eq!(
            kana.decode_byte(value),
            source_control(290, value).unwrap_or(kana_raw)
        );
        assert_eq!(
            latin.decode_byte(value),
            source_control(1027, value).unwrap_or(latin_raw)
        );
    }
    assert_ne!(katakana_char(0x81), latin_char(0x81));
    assert!(is_katakana_ccsid(Some(930)) && is_katakana_ccsid(Some(5026)));
    assert!(!is_katakana_ccsid(None));
    assert!(!is_katakana_ccsid(Some(939)));
    for value in ["[", "]", "^", "`", "{", "}", "~", "¢"] {
        assert!(is_katakana_290_invalid_char(&u(value)));
        assert!(!is_katakana_290_invalid_char(&u(&format!("{value}A"))));
    }
    for value in ["", "A", "日本", "😀"] {
        assert!(!is_katakana_290_invalid_char(&u(value)));
    }
}

#[test]
fn text_catalog_has_unique_supported_writable_candidates_without_order_contract() {
    let mut ids = HashSet::new();
    for descriptor in TEXT_CCSIDS {
        assert!(ids.insert(descriptor.ccsid));
        assert!(!descriptor.label.is_empty());
        assert!(can_decode_ccsid(descriptor.ccsid));
        assert_eq!(can_encode_ccsid(descriptor.ccsid), descriptor.writable);
        assert!(!ccsid_label(descriptor.ccsid).is_empty());
    }
    for ccsid in [819, 932, 943, 1208, 1200] {
        assert!(ids.contains(&ccsid));
        assert!(can_encode_ccsid(ccsid));
    }
    for ccsid in [0, u32::MAX] {
        assert!(!can_decode_ccsid(ccsid));
        assert!(!can_encode_ccsid(ccsid));
        assert_eq!(
            decode_ccsid_text(ccsid, &[]).unwrap_err().kind,
            CodecErrorKind::UnsupportedCcsid
        );
        assert_eq!(
            encode_ccsid_text(ccsid, "", LineEnding::Lf)
                .unwrap_err()
                .kind,
            CodecErrorKind::UnsupportedCcsid
        );
    }
}

#[test]
fn latin1_text_maps_all_bytes_to_identical_unicode_values() {
    let bytes: Vec<_> = (0..=255u8).collect();
    let expected: String = (0..=255u8).map(char::from).collect();
    let decoded = decode_ccsid_text(819, &bytes).unwrap();
    assert_eq!(decoded.text, expected);
    assert_eq!(decoded.newline, LineEnding::Lf);
    let encoded = encode_ccsid_text(819, &expected, LineEnding::Nel).unwrap();
    assert_eq!(encoded.bytes, bytes);
    assert_eq!(encoded.substituted, 0);
    for ccsid in [819, 850, 437, 1252, 5348] {
        let unmapped = encode_ccsid_text(ccsid, "😀", LineEnding::Lf).unwrap();
        assert_eq!(unmapped.substituted, 1);
        assert_eq!(unmapped.bytes.len(), 1);
    }
}

#[test]
fn text_encoders_accept_native_strings_in_every_encoding_family() {
    // String excludes unpaired surrogates; no raw-unit compatibility entry point is required.
    for ccsid in [
        37, 930, 1399, 819, 850, 437, 1252, 5348, 932, 943, 1208, 1200, 1202, 13488, 13490, 17584,
    ] {
        let encoded = encode_ccsid_text(ccsid, "A", LineEnding::Lf).unwrap();
        assert_eq!(encoded.substituted, 0);
        assert_eq!(decode_ccsid_text(ccsid, &encoded.bytes).unwrap().text, "A");
        let empty = encode_ccsid_text(ccsid, "", LineEnding::Lf).unwrap();
        assert_eq!(empty.substituted, 0);
        assert!(empty.bytes.is_empty());
        assert!(decode_ccsid_text(ccsid, &[]).unwrap().text.is_empty());
    }
}

#[test]
fn utf_text_roundtrips_bom_endianness_and_supplementary_scalars() {
    let text = "A日本😀\n";
    for ccsid in [1208, 1200, 1202, 13488, 13490, 17584] {
        let encoded = encode_ccsid_text(ccsid, text, LineEnding::Lf).unwrap();
        assert_eq!(encoded.substituted, 0);
        assert_eq!(decode_ccsid_text(ccsid, &encoded.bytes).unwrap().text, text);
    }
    assert_eq!(
        decode_ccsid_text(1208, &[0xef, 0xbb, 0xbf, 65])
            .unwrap()
            .text,
        "A"
    );
    assert_eq!(
        decode_ccsid_text(1200, &[0xfe, 0xff, 0, 65]).unwrap().text,
        "A"
    );
    assert_eq!(
        decode_ccsid_text(1202, &[0xff, 0xfe, 65, 0]).unwrap().text,
        "A"
    );
    assert_eq!(
        encode_ccsid_text(1200, "A😀", LineEnding::Lf)
            .unwrap()
            .bytes,
        [0, 65, 0xd8, 0x3d, 0xde, 0]
    );
    assert_eq!(
        encode_ccsid_text(1202, "A😀", LineEnding::Lf)
            .unwrap()
            .bytes,
        [65, 0, 0x3d, 0xd8, 0, 0xde]
    );
    for bytes in [vec![0x80], vec![0xc0, 0x80], vec![0xf0, 0x9f]] {
        assert_eq!(
            decode_ccsid_text(1208, &bytes).unwrap_err().kind,
            CodecErrorKind::InvalidText
        );
    }
    for (ccsid, bytes) in [
        (1200, vec![0]),
        (1200, vec![0xd8, 0]),
        (1202, vec![0, 0xdc]),
        (1200, vec![0xd8, 0, 0, 65]),
    ] {
        assert_eq!(
            decode_ccsid_text(ccsid, &bytes).unwrap_err().kind,
            CodecErrorKind::InvalidText
        );
    }
}

#[test]
fn nel_normalization_is_ebcdic_only_and_retains_the_selected_newline_style() {
    for ccsid in [37, 930, 939, 1399] {
        let original = "A\nB\n";
        let bytes = encode_ccsid_text(ccsid, original, LineEnding::Nel)
            .unwrap()
            .bytes;
        let decoded = decode_ccsid_text(ccsid, &bytes).unwrap();
        assert_eq!(decoded.text, original);
        assert_eq!(decoded.newline, LineEnding::Nel);
        let bytes = encode_ccsid_text(ccsid, original, LineEnding::Lf)
            .unwrap()
            .bytes;
        let decoded = decode_ccsid_text(ccsid, &bytes).unwrap();
        assert_eq!(decoded.text, original);
        assert_eq!(decoded.newline, LineEnding::Lf);
    }
    for ccsid in [819, 1208, 1200] {
        let original = "A\u{85}B\n";
        let bytes = encode_ccsid_text(ccsid, original, LineEnding::Nel)
            .unwrap()
            .bytes;
        let decoded = decode_ccsid_text(ccsid, &bytes).unwrap();
        assert_eq!(decoded.text, original);
        assert_eq!(decoded.newline, LineEnding::Lf);
    }
}

#[test]
fn ibm_932_and_943_keep_distinct_mapping_and_preferred_encode_vectors() {
    // research F5/F6: IBM numeric facts, not WHATWG/Node ShiftJIS expectations.
    for ccsid in [932, 943] {
        for (bytes, expected) in [
            (&[0x1a][..], "\u{1c}"),
            (&[0x1c][..], "\u{7f}"),
            (&[0x7f][..], "\u{1a}"),
            (&[0x5c][..], "¥"),
        ] {
            assert_eq!(decode_ccsid_text(ccsid, bytes).unwrap().text, expected);
        }
        assert_eq!(
            encode_ccsid_text(ccsid, "¥", LineEnding::Lf).unwrap().bytes,
            [0x5c]
        );
        assert_eq!(
            decode_ccsid_text(ccsid, &[0x81]).unwrap_err().kind,
            CodecErrorKind::InvalidText
        );
        for unmapped in ["\u{10ffff}", "\u{34f}"] {
            // D7: an unmapped scalar, including ICU's empty-output case, must remain visible as replacement.
            let replacement = encode_ccsid_text(ccsid, unmapped, LineEnding::Lf).unwrap();
            assert_eq!(replacement.bytes, [0xfc, 0xfc]);
            assert_eq!(replacement.substituted, 1);
        }
        let replacements =
            encode_ccsid_text(ccsid, "\u{10ffff}\u{10fffe}", LineEnding::Lf).unwrap();
        assert_eq!(replacements.bytes, [0xfc, 0xfc, 0xfc, 0xfc]);
        assert_eq!(replacements.substituted, 2);
    }
    assert_eq!(decode_ccsid_text(932, &[0xfe]).unwrap().text, "\\");
    assert_eq!(
        encode_ccsid_text(932, "\\", LineEnding::Lf).unwrap().bytes,
        [0xfe]
    );
    assert_eq!(decode_ccsid_text(943, &[0x81, 0x60]).unwrap().text, "〜");
    assert_eq!(decode_ccsid_text(943, &[0xfa, 0x4a]).unwrap().text, "Ⅰ");
    let preferred = encode_ccsid_text(943, "Ⅰ", LineEnding::Lf).unwrap();
    assert_eq!(preferred.bytes, [0xfa, 0x4a]);
    assert_eq!(preferred.substituted, 0);
    // UCM |2 is not a valid encode mapping: a backslash must not silently become SUB.
    let backslash = encode_ccsid_text(943, "\\", LineEnding::Lf).unwrap();
    assert_eq!(backslash.bytes, [0xfc, 0xfc]);
    assert_eq!(backslash.substituted, 1);
}
