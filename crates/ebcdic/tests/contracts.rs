use serde_json::Value;
use std::sync::OnceLock;
use ts5250_ebcdic::{
    CcsidText, Codec, CodecError, CodecErrorKind, LineEnding, TEXT_CCSIDS, can_decode_ccsid,
    can_encode_ccsid, ccsid_label, codec_for_ccsid, decode_ccsid_text, encode_ccsid_text,
    is_ebcdic_ccsid, is_katakana_290_invalid_char, is_katakana_ccsid, is_pure_dbcs_ccsid,
    katakana_char, latin_char, pure_dbcs_codec_for_ccsid,
};

fn newline_name(newline: LineEnding) -> &'static str {
    match newline {
        LineEnding::Lf => "lf",
        LineEnding::Nel => "nel",
    }
}

fn check_text_error(error: CodecError, outcome: &Value) {
    let expected = &outcome["error"];
    let kind = match error.kind {
        CodecErrorKind::UnsupportedCcsid => "UnsupportedCcsid",
        CodecErrorKind::DecodeOnly => "DecodeOnly",
        CodecErrorKind::InvalidText => "InvalidText",
        CodecErrorKind::UnsupportedPureDbcsCcsid => {
            panic!("text factory must reject pure CCSID in the regular family")
        }
    };
    assert_eq!(kind, expected["kind"].as_str().unwrap());
    // fatalの意味は比較する。文言はfixture自身がNode/ICUの版に依存すると明記している。
    if error.kind != CodecErrorKind::InvalidText {
        assert_eq!(error.to_string(), expected["message"].as_str().unwrap());
    }
}

fn check_text_decode(actual: Result<CcsidText, CodecError>, expected: &Value) {
    match actual {
        Ok(result) => {
            assert_eq!(result.text, units(&expected["ok"]["units"]));
            assert_eq!(
                newline_name(result.newline),
                expected["ok"]["newline"].as_str().unwrap()
            );
        }
        Err(error) => check_text_error(error, expected),
    }
}

fn fixture() -> &'static Value {
    static VALUE: OnceLock<Value> = OnceLock::new();
    VALUE.get_or_init(|| {
        serde_json::from_str(include_str!("../../../contracts/ebcdic/fixtures.json")).unwrap()
    })
}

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

fn check_encodings(codec: Codec, observed: &Value) {
    for row in observed["encode_codepoints"].as_array().unwrap() {
        let cp = u32::try_from(row[0].as_u64().unwrap()).unwrap();
        let input: Vec<_> = char::from_u32(cp)
            .unwrap()
            .encode_utf16(&mut [0; 2])
            .to_vec();
        let result = codec.encode(&input);
        assert_eq!(result.bytes, bytes(&row[1]), "{} U+{cp:X}", codec.ccsid());
        assert_eq!(result.substituted as u64, row[2].as_u64().unwrap());
    }
    for row in observed["encode_cases"].as_array().unwrap() {
        let result = codec.encode(&units(&row["input"]));
        assert_eq!(
            result.bytes,
            bytes(&row["expected"]["bytes"]),
            "{} {:?}",
            codec.ccsid(),
            row["input"]
        );
        assert_eq!(
            result.substituted as u64,
            row["expected"]["substituted"].as_u64().unwrap()
        );
    }
}

#[test]
fn factories_keep_canonical_aliases_and_unknown_rejection() {
    for row in fixture()["factory_results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["family"] == "codec")
    {
        let ccsid = row["requested"].as_u64().unwrap() as u32;
        let expected = &row["outcome"];
        match codec_for_ccsid(ccsid) {
            Ok(codec) => {
                assert_eq!(
                    codec.ccsid() as u64,
                    expected["ok"]["ccsid"].as_u64().unwrap()
                );
                assert_eq!(
                    codec.is_dbcs(),
                    expected["ok"]["is_dbcs"].as_bool().unwrap()
                );
                assert_eq!(
                    format!("codec:{}", codec.ccsid()),
                    expected["ok"]["observations_ref"].as_str().unwrap()
                );
            }
            Err(error) => {
                assert_eq!(error.kind, CodecErrorKind::UnsupportedCcsid);
                assert_eq!(
                    error.to_string(),
                    expected["error"]["message"].as_str().unwrap()
                );
            }
        }
    }
}

#[test]
fn sbcs_all_bytes_and_encode_fallbacks_match_original() {
    for ccsid in [37, 273, 290, 1027] {
        let codec = codec_for_ccsid(ccsid).unwrap();
        let observed = &fixture()["codecs"][format!("codec:{ccsid}")];
        for b in 0..=255u8 {
            assert_eq!(
                codec.decode_byte(b) as u64,
                observed["decode_byte"][usize::from(b)].as_u64().unwrap()
            );
            assert_eq!(codec.decode(&[b]), vec![codec.decode_byte(b) as u16]);
        }
        assert_eq!(codec.decode_dbcs_pair(0x42, 0x60), None);
        assert_eq!(codec.encode_dbcs_char(0x6f22), None);
        for row in observed["decode_cases"].as_array().unwrap() {
            assert_eq!(
                codec.decode(&bytes(&row["input"])),
                units(&row["original_units"])
            );
        }
        check_encodings(codec, observed);
    }
}

#[test]
fn mixed_all_pairs_encoding_and_shifts_match_original() {
    for ccsid in [930, 939, 1399] {
        let codec = codec_for_ccsid(ccsid).unwrap();
        let observed = &fixture()["codecs"][format!("codec:{ccsid}")];
        assert_eq!(observed["decode_pairs"].as_array().unwrap().len(), 65536);
        for b in 0..=255u8 {
            assert_eq!(
                codec.decode_byte(b) as u64,
                observed["decode_byte"][usize::from(b)].as_u64().unwrap()
            );
        }
        for pair in 0..=65535u16 {
            let [b1, b2] = pair.to_be_bytes();
            assert_eq!(
                u64::from(codec.decode_dbcs_pair(b1, b2).unwrap()),
                observed["decode_pairs"][usize::from(pair)]
                    .as_u64()
                    .unwrap()
            );
        }
        for row in observed["encode_dbcs"]
            .as_array()
            .unwrap()
            .iter()
            .chain(observed["dbcs_lookup_cases"].as_array().unwrap())
        {
            let got = codec.encode_dbcs_char(row[0].as_u64().unwrap() as u32);
            assert_eq!(got.map(u64::from), row[1].as_u64());
        }
        for row in observed["decode_cases"].as_array().unwrap() {
            assert_eq!(
                codec.decode(&bytes(&row["input"])),
                units(&row["original_units"]),
                "{ccsid} {:?}",
                row["input"]
            );
        }
        check_encodings(codec, observed);
    }
}

#[test]
fn mixed_supplementary_decode_keeps_all_303_code_points() {
    let rows = fixture()["supplementary_differences"].as_array().unwrap();
    assert_eq!(rows.len(), 303);
    let codec = codec_for_ccsid(1399).unwrap();
    for row in rows {
        let observation = row["observations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["codec"] == "codec:1399")
            .unwrap();
        let result = codec.decode(&bytes(&observation["input"]));
        assert_eq!(result, units(&row["corrected_units"]));
        assert_ne!(result, units(&observation["original_units"]));
        assert_eq!(result.len(), 2);
        assert_eq!(
            char::decode_utf16(result).next().unwrap().unwrap() as u32,
            row["code_point"].as_u64().unwrap() as u32
        );
        let encoded = codec.encode(&units(&row["corrected_units"]));
        assert_eq!(encoded.bytes, bytes(&observation["input"]));
        assert_eq!(encoded.substituted, 0);
    }
}

#[test]
fn pure_factory_rejects_other_families_and_matches_predicate() {
    for row in fixture()["factory_results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["family"] == "pure")
    {
        let ccsid = row["requested"].as_u64().unwrap() as u32;
        let expected = &row["outcome"];
        assert_eq!(is_pure_dbcs_ccsid(ccsid), expected.get("ok").is_some());
        match pure_dbcs_codec_for_ccsid(ccsid) {
            Ok(codec) => {
                assert_eq!(
                    u64::from(codec.ccsid()),
                    expected["ok"]["ccsid"].as_u64().unwrap()
                );
                assert_eq!(
                    codec.is_dbcs(),
                    expected["ok"]["is_dbcs"].as_bool().unwrap()
                );
                assert_eq!(
                    format!("pure:{}", codec.ccsid()),
                    expected["ok"]["observations_ref"].as_str().unwrap()
                );
            }
            Err(error) => {
                assert_eq!(error.kind, CodecErrorKind::UnsupportedPureDbcsCcsid);
                assert_eq!(error.ccsid, ccsid);
                assert_eq!(
                    error.to_string(),
                    expected["error"]["message"].as_str().unwrap()
                );
            }
        }
    }
}

#[test]
fn pure_all_pairs_encoding_and_incomplete_inputs_match_contract() {
    for ccsid in [16684, 300] {
        let codec = pure_dbcs_codec_for_ccsid(ccsid).unwrap();
        let observed = &fixture()["codecs"][format!("pure:{ccsid}")];
        assert_eq!(observed["decode_pairs"].as_array().unwrap().len(), 65536);
        for byte in 0..=255u8 {
            assert_eq!(
                u64::from(codec.decode_byte(byte)),
                observed["decode_byte"][usize::from(byte)].as_u64().unwrap()
            );
        }
        for pair in 0..=65535u16 {
            let [b1, b2] = pair.to_be_bytes();
            let cp = observed["decode_pairs"][usize::from(pair)]
                .as_u64()
                .unwrap() as u32;
            assert_eq!(codec.decode_dbcs_pair(b1, b2), Some(cp));
            // 表の完全CPを使う。旧版との差は20261114-native-ebcdic D2に基づく。
            let expected = char::from_u32(cp)
                .unwrap()
                .encode_utf16(&mut [0; 2])
                .to_vec();
            assert_eq!(codec.decode(&[b1, b2]), expected, "{ccsid} {pair:04X}");
        }
        for row in observed["encode_dbcs"]
            .as_array()
            .unwrap()
            .iter()
            .chain(observed["dbcs_lookup_cases"].as_array().unwrap())
        {
            assert_eq!(
                codec
                    .encode_dbcs_char(row[0].as_u64().unwrap() as u32)
                    .map(u64::from),
                row[1].as_u64()
            );
        }
        for row in observed["decode_cases"].as_array().unwrap() {
            assert_eq!(
                codec.decode(&bytes(&row["input"])),
                units(&row["original_units"]),
                "{ccsid} {:?}",
                row["input"]
            );
        }
        check_encodings(codec, observed);
    }
}

#[test]
fn pure_supplementary_decode_keeps_all_303_code_points() {
    let rows = fixture()["supplementary_differences"].as_array().unwrap();
    assert_eq!(rows.len(), 303);
    for ccsid in [16684, 300] {
        let codec = pure_dbcs_codec_for_ccsid(ccsid).unwrap();
        for row in rows {
            let id = format!("pure:{ccsid}");
            let observed = row["observations"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["codec"] == id)
                .unwrap();
            let result = codec.decode(&bytes(&observed["input"]));
            assert_eq!(result, units(&row["corrected_units"]));
            assert_ne!(result, units(&observed["original_units"]));
            assert_eq!(result.len(), 2);
            assert_eq!(
                char::decode_utf16(result).next().unwrap().unwrap() as u32,
                row["code_point"].as_u64().unwrap() as u32
            );
            let encoded = codec.encode(&units(&row["corrected_units"]));
            assert_eq!(encoded.bytes, bytes(&observed["input"]));
            assert_eq!(encoded.substituted, 0);
        }
    }
}

#[test]
fn pure_300_overlays_do_not_change_shared_1399_or_16684() {
    let patched = pure_dbcs_codec_for_ccsid(300).unwrap();
    let diff = &fixture()["ccsid300_differences"];
    assert_eq!(diff["decode"].as_array().unwrap().len(), 5);
    assert_eq!(diff["encode"].as_array().unwrap().len(), 10);
    for row in diff["decode"].as_array().unwrap() {
        let pair = row[0].as_u64().unwrap() as u16;
        let [b1, b2] = pair.to_be_bytes();
        assert_eq!(
            patched.decode_dbcs_pair(b1, b2).map(u64::from),
            row[1].as_u64()
        );
    }
    for row in diff["encode"].as_array().unwrap() {
        assert_eq!(
            patched
                .encode_dbcs_char(row[0].as_u64().unwrap() as u32)
                .map(u64::from),
            row[1].as_u64()
        );
    }
    let pure = pure_dbcs_codec_for_ccsid(16684).unwrap();
    let mixed = codec_for_ccsid(1399).unwrap();
    for pair in 0..=65535u16 {
        let [b1, b2] = pair.to_be_bytes();
        let expected = fixture()["codecs"]["pure:16684"]["decode_pairs"][usize::from(pair)]
            .as_u64()
            .unwrap();
        assert_eq!(pure.decode_dbcs_pair(b1, b2).map(u64::from), Some(expected));
        assert_eq!(
            mixed.decode_dbcs_pair(b1, b2).map(u64::from),
            Some(expected)
        );
    }
    for row in fixture()["tables"]["1399"]["dbcs"]["encode"]
        .as_array()
        .unwrap()
    {
        let cp = row[0].as_u64().unwrap() as u32;
        assert_eq!(pure.encode_dbcs_char(cp).map(u64::from), row[1].as_u64());
        assert_eq!(mixed.encode_dbcs_char(cp).map(u64::from), row[1].as_u64());
    }
}

#[test]
fn katakana_and_latin_all_bytes_and_exact_invalid_strings_match_original() {
    let observed = &fixture()["katakana"];
    assert_eq!(observed["chars"].as_array().unwrap().len(), 256);
    assert_eq!(observed["latin"].as_array().unwrap().len(), 256);
    for byte in 0..=255u8 {
        assert_eq!(
            vec![katakana_char(byte)],
            units(&observed["chars"][usize::from(byte)])
        );
        assert_eq!(
            vec![latin_char(byte)],
            units(&observed["latin"][usize::from(byte)])
        );
    }
    for row in observed["ccsids"].as_array().unwrap() {
        assert_eq!(
            is_katakana_ccsid(row["ccsid"].as_u64().map(|v| v as u32)),
            row["expected"].as_bool().unwrap()
        );
    }
    for row in observed["invalid"].as_array().unwrap() {
        assert_eq!(
            is_katakana_290_invalid_char(&units(&row["input"])),
            row["expected"].as_bool().unwrap(),
            "{:?}",
            row["input"]
        );
    }
}

#[test]
fn catalog_candidates_order_labels_and_writable_flags_match_original() {
    let observed = &fixture()["catalog"];
    assert_eq!(TEXT_CCSIDS.len(), 13);
    assert_eq!(
        TEXT_CCSIDS.len(),
        observed["entries"].as_array().unwrap().len()
    );
    for (descriptor, row) in TEXT_CCSIDS
        .iter()
        .zip(observed["entries"].as_array().unwrap())
    {
        assert_eq!(u64::from(descriptor.ccsid), row["ccsid"].as_u64().unwrap());
        assert_eq!(descriptor.label, row["label"].as_str().unwrap());
        assert_eq!(descriptor.writable, row["writable"].as_bool().unwrap());
    }
    for row in observed["labels"].as_array().unwrap() {
        assert_eq!(
            ccsid_label(row["ccsid"].as_u64().unwrap() as u32),
            row["label"].as_str().unwrap()
        );
    }
}

#[test]
fn text_capabilities_and_all_single_bytes_match_original() {
    let observed = &fixture()["text"];
    for row in observed["capabilities"].as_array().unwrap() {
        let ccsid = row["ccsid"].as_u64().unwrap() as u32;
        assert_eq!(can_decode_ccsid(ccsid), row["decode"].as_bool().unwrap());
        assert_eq!(can_encode_ccsid(ccsid), row["encode"].as_bool().unwrap());
        assert_eq!(is_ebcdic_ccsid(ccsid), row["ebcdic"].as_bool().unwrap());
    }
    for (ccsid, rows) in observed["single_byte"].as_object().unwrap() {
        let ccsid = ccsid.parse::<u32>().unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 256);
        for (byte, expected) in rows.as_array().unwrap().iter().enumerate() {
            check_text_decode(decode_ccsid_text(ccsid, &[byte as u8]), expected);
        }
    }
}

#[test]
fn text_decoding_preserves_fatal_bom_and_nel_boundaries() {
    for row in fixture()["text"]["decode_cases"].as_array().unwrap() {
        let ccsid = row["ccsid"].as_u64().unwrap() as u32;
        check_text_decode(
            decode_ccsid_text(ccsid, &bytes(&row["input"])),
            &row["outcome"],
        );
    }
}

#[test]
fn text_encoding_preserves_raw_utf16_substitution_and_newline_options() {
    for row in fixture()["text"]["encode_cases"].as_array().unwrap() {
        let ccsid = row["ccsid"].as_u64().unwrap() as u32;
        let newline = match row["newline"].as_str().unwrap() {
            "nel" => LineEnding::Nel,
            "lf" | "omitted" => LineEnding::Lf,
            _ => panic!("unexpected fixture newline"),
        };
        match encode_ccsid_text(ccsid, &units(&row["input"]), newline) {
            Ok(result) => {
                assert_eq!(
                    result.bytes,
                    bytes(&row["outcome"]["ok"]["bytes"]),
                    "{ccsid} {:?}",
                    row["input"]
                );
                assert_eq!(
                    result.substituted as u64,
                    row["outcome"]["ok"]["substituted"].as_u64().unwrap()
                );
            }
            Err(error) => check_text_error(error, &row["outcome"]),
        }
    }
}

#[test]
fn shift_jis_all_pairs_match_original_icu_contract() {
    for ccsid in [932, 943] {
        let observed = &fixture()["text"]["shift_jis"][ccsid.to_string()];
        let rows = observed["pairs"].as_array().unwrap();
        assert_eq!(rows.len(), 65536);
        for (pair, expected) in rows.iter().enumerate() {
            let input = (pair as u16).to_be_bytes();
            let result = decode_ccsid_text(ccsid, &input);
            if expected.is_null() {
                assert_eq!(result.unwrap_err().kind, CodecErrorKind::InvalidText);
            } else {
                let result = result.unwrap();
                assert_eq!(result.text, units(expected), "{ccsid} pair={pair:04X}");
                assert_eq!(result.newline, LineEnding::Lf);
            }
        }
    }
}

#[test]
fn ebcdic_text_supplementary_characters_remain_complete_before_nel_detection() {
    let rows = fixture()["supplementary_differences"].as_array().unwrap();
    assert_eq!(rows.len(), 303);
    for row in rows {
        let pair = (row["pair"].as_u64().unwrap() as u16).to_be_bytes();
        let result = decode_ccsid_text(1399, &[0x0e, pair[0], pair[1], 0x0f]).unwrap();
        assert_eq!(result.text, units(&row["corrected_text_1399"]["units"]));
        assert_eq!(
            newline_name(result.newline),
            row["corrected_text_1399"]["newline"].as_str().unwrap()
        );
        assert_ne!(result.text, units(&row["original_text_1399"]["units"]));
    }
}
