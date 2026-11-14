use serde_json::Value;
use std::sync::OnceLock;
use ts5250_base::{
    device_env::{KatakanaVariant, device_env_for},
    evidence_fonts::{EVIDENCE_FONTS, STD_MONO_STACK, evidence_font_index},
};

fn fixture() -> &'static Value {
    static VALUE: OnceLock<Value> = OnceLock::new();
    VALUE.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../contracts/base-support/fixtures.json"
        ))
        .unwrap()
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

fn string_tag(value: &Value) -> Option<String> {
    match value["kind"].as_str().unwrap() {
        "undefined" => None,
        "string" => Some(String::from_utf16(&units(&value["units"])).unwrap()),
        other => panic!("unexpected string tag {other}"),
    }
}

#[test]
fn device_values_variants_and_unknown_ccsids_match_original() {
    let rows = fixture()["device"]["cases"].as_array().unwrap();
    assert_eq!(rows.len(), 48);
    for row in rows {
        assert_eq!(row["scope"], "rust_replay");
        let variant = match string_tag(&row["variant"]).as_deref() {
            None => None,
            Some("katakana") => Some(KatakanaVariant::Katakana),
            Some("katakana-ex") => Some(KatakanaVariant::KatakanaEx),
            other => panic!("unexpected variant {other:?}"),
        };
        let result = device_env_for(
            u32::try_from(row["ccsid"].as_u64().unwrap()).unwrap(),
            variant,
        );
        if row["expected"].is_null() {
            assert_eq!(result, None);
        } else {
            let result = result.unwrap();
            assert_eq!(
                result.kbd_type,
                row["expected"]["kbd_type"].as_str().unwrap()
            );
            assert_eq!(
                u64::from(result.code_page),
                row["expected"]["code_page"].as_u64().unwrap()
            );
            assert_eq!(
                u64::from(result.char_set),
                row["expected"]["char_set"].as_u64().unwrap()
            );
        }
    }
    assert_eq!(
        fixture()["device"]["identity"]["scope"],
        "js_reference_only"
    );
    assert_eq!(fixture()["device"]["identity"]["rust_replay"], false);
}

#[test]
fn evidence_font_candidates_stacks_order_and_selection_match_original() {
    let observed = &fixture()["fonts"];
    assert_eq!(STD_MONO_STACK, observed["standard_stack"].as_str().unwrap());
    assert_eq!(EVIDENCE_FONTS.len(), 7);
    assert_eq!(
        observed["entries"].as_array().unwrap().len(),
        EVIDENCE_FONTS.len()
    );
    for (font, row) in EVIDENCE_FONTS
        .iter()
        .zip(observed["entries"].as_array().unwrap())
    {
        assert_eq!(font.id, row["id"].as_str().unwrap());
        assert_eq!(font.label, row["label"].as_str().unwrap());
        assert_eq!(font.stack, row["stack"].as_str().unwrap());
    }
    for row in observed["indexes"].as_array().unwrap() {
        assert_eq!(
            evidence_font_index(string_tag(&row["id"]).as_deref()) as u64,
            row["expected"].as_u64().unwrap()
        );
    }
}
