use serde_json::Value;
use std::sync::OnceLock;
use ts5250_base::errors::{
    describe_socket_error, describe_socket_error_utf16, with_socket_hint, with_socket_hint_utf16,
};
use ts5250_base::tcp_keepalive::{
    TCP_KEEPALIVE_DEFAULTS, TcpKeepAliveOptions, tcp_keep_alive_args,
};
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

#[test]
fn socket_hints_keep_raw_units_and_exact_message_contents() {
    let rows = fixture()["socket"]["cases"].as_array().unwrap();
    assert_eq!(rows.len(), 126);
    let mut replayed = 0;
    for row in rows {
        if row["scope"] == "js_runtime_only" {
            continue;
        }
        assert_eq!(row["scope"], "rust_replay");
        replayed += 1;
        let code = match row["code"]["kind"].as_str().unwrap() {
            "undefined" => None,
            "string" => Some(units(&row["code"]["units"])),
            other => panic!("unexpected code tag {other}"),
        };
        let message = units(&row["message_units"]);
        let description = describe_socket_error_utf16(code.as_deref());
        assert_eq!(
            description.map(|s| s.encode_utf16().collect::<Vec<_>>()),
            if row["description_units"].is_null() {
                None
            } else {
                Some(units(&row["description_units"]))
            }
        );
        assert_eq!(
            with_socket_hint_utf16(&message, code.as_deref()),
            units(&row["expected_units"])
        );
        // 整形式のときは便宜str入口も同じ結果。raw入口をlossy変換で代用しない。
        if let (Ok(message), Ok(code)) = (
            String::from_utf16(&message),
            code.as_ref().map(|u| String::from_utf16(u)).transpose(),
        ) {
            assert_eq!(describe_socket_error(code.as_deref()), description);
            assert_eq!(
                with_socket_hint(&message, code.as_deref())
                    .encode_utf16()
                    .collect::<Vec<_>>(),
                units(&row["expected_units"])
            );
        }
    }
    assert_eq!(replayed, 119);
}

fn number_tag(value: &Value) -> Option<f64> {
    match value["kind"].as_str().unwrap() {
        "undefined" => None,
        "number" => Some(if let Some(n) = value["value"].as_f64() {
            n
        } else {
            match value["special"].as_str().unwrap() {
                "nan" => f64::NAN,
                "positive_infinity" => f64::INFINITY,
                "negative_infinity" => f64::NEG_INFINITY,
                "negative_zero" => -0.0,
                other => panic!("unexpected number special {other}"),
            }
        }),
        other => panic!("unexpected number tag {other}"),
    }
}

#[test]
fn keepalive_preserves_defaults_finite_boundaries_and_rejection_priority() {
    let observed = &fixture()["keepalive"];
    assert_eq!(
        u64::from(TCP_KEEPALIVE_DEFAULTS.initial_delay_ms()),
        observed["defaults"]["initialDelayMs"].as_u64().unwrap()
    );
    assert_eq!(
        u64::from(TCP_KEEPALIVE_DEFAULTS.interval_ms()),
        observed["defaults"]["intervalMs"].as_u64().unwrap()
    );
    assert_eq!(
        u64::from(TCP_KEEPALIVE_DEFAULTS.count()),
        observed["defaults"]["count"].as_u64().unwrap()
    );
    let rows = observed["cases"].as_array().unwrap();
    assert_eq!(rows.len(), 100);
    let mut replayed = 0;
    for row in rows {
        if row["scope"] == "js_runtime_only" {
            continue;
        }
        assert_eq!(row["scope"], "rust_replay");
        replayed += 1;
        let mut options = TcpKeepAliveOptions::default();
        match row["input"]["kind"].as_str().unwrap() {
            "undefined" => {}
            "object" => {
                for entry in row["input"]["entries"].as_array().unwrap() {
                    match String::from_utf16(&units(&entry["key"])).unwrap().as_str() {
                        "initialDelayMs" => options.initial_delay_ms = number_tag(&entry["value"]),
                        "intervalMs" => options.interval_ms = number_tag(&entry["value"]),
                        "count" => options.count = number_tag(&entry["value"]),
                        other => panic!("unexpected field {other}"),
                    }
                }
            }
            other => panic!("unexpected options tag {other}"),
        }
        match tcp_keep_alive_args(options) {
            Ok(args) => assert_eq!(
                serde_json::json!([
                    args.enabled(),
                    args.initial_delay_ms(),
                    args.interval_ms(),
                    args.count()
                ]),
                row["outcome"]["ok"],
                "{}",
                row["id"]
            ),
            Err(error) => {
                assert_eq!(row["outcome"]["error"]["name"], "RangeError");
                assert_eq!(
                    error.to_string().encode_utf16().collect::<Vec<_>>(),
                    units(&row["outcome"]["error"]["message_units"]),
                    "{}",
                    row["id"]
                );
            }
        }
    }
    assert_eq!(replayed, 75);
}
