//! Shared saved-value decoding for wire contracts. No Node or original source is executed here.
#![allow(dead_code)]
use serde_json::{Value, json};
use std::sync::OnceLock;
use ts5250_tn5250::WireError;

/// Load the committed snapshot once across tests, retaining its explicit scope classifications.
pub fn fixture() -> &'static Value {
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../contracts/tn5250-wire/fixtures.json"
        ))
        .unwrap()
    })
}
/// Select a complete family; each test separately asserts its exact operation inventory.
pub fn cases(group: &str) -> &'static [Value] {
    fixture()[group]["cases"].as_array().unwrap()
}
fn units(value: &Value) -> Vec<u16> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| u16::try_from(v.as_u64().unwrap()).unwrap())
        .collect()
}
fn from_units(value: &Value) -> Value {
    let raw = units(value);
    match String::from_utf16(&raw) {
        Ok(text) => json!(text),
        Err(_) => json!({"$utf16":raw}),
    }
}
/// Restore RLE, raw UTF16, IEEE bits and own undefined without lossy surrogate replacement.
pub fn restore(value: &Value) -> Value {
    match value["kind"].as_str().unwrap() {
        "undefined" => json!({"$undefined":true}),
        "null" => Value::Null,
        "boolean" => value["value"].clone(),
        "string" => from_units(&value["units"]),
        "number" => {
            let bits = u64::from_str_radix(value["bits"].as_str().unwrap(), 16).unwrap();
            let n = f64::from_bits(bits);
            serde_json::Number::from_f64(n)
                .map(Value::Number)
                .unwrap_or_else(|| json!({"$number_bits":format!("{bits:016x}")}))
        }
        "array" => {
            let values = if value["encoding"] == "rle" {
                let mut out = Vec::new();
                for run in value["runs"].as_array().unwrap() {
                    let count = usize::try_from(run["count"].as_u64().unwrap()).unwrap();
                    let item = restore(&run["item"]);
                    out.extend(std::iter::repeat_n(item, count));
                }
                assert_eq!(out.len() as u64, value["length"].as_u64().unwrap());
                out
            } else {
                value["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(restore)
                    .collect()
            };
            Value::Array(values)
        }
        "object" => Value::Object(
            value["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| {
                    let key = String::from_utf16(&units(&entry["key"]))
                        .expect("fixed synthetic property name");
                    (key, restore(&entry["value"]))
                })
                .collect(),
        ),
        _ => panic!("unknown saved value tag"),
    }
}
/// Encode a projected Rust value into the original observation wrapper, including nested observers.
pub fn tag(value: &Value) -> Value {
    match value {
        Value::Null => json!({"kind":"null"}),
        Value::Bool(v) => json!({"kind":"boolean","value":v}),
        Value::String(s) => json!({"kind":"string","units":s.encode_utf16().collect::<Vec<_>>()}),
        Value::Number(n) => {
            let value = n.as_f64().unwrap();
            let bits = format!("{:016x}", value.to_bits());
            if value == 0.0 && value.is_sign_negative() {
                json!({"kind":"number","bits":bits,"special":"negative_zero"})
            } else {
                json!({"kind":"number","bits":bits,"value":value})
            }
        }
        Value::Array(values) => {
            let items: Vec<_> = values.iter().map(tag).collect();
            if items.len() >= 64 {
                let mut runs: Vec<(usize, Value)> = Vec::new();
                for item in &items {
                    match runs.last_mut() {
                        Some((count, previous)) if previous == item => *count += 1,
                        _ => runs.push((1, item.clone())),
                    }
                }
                if runs.len() * 2 < items.len() {
                    return json!({"kind":"array","encoding":"rle","length":items.len(),"runs":runs.into_iter().map(|(count,item)|json!({"count":count,"item":item})).collect::<Vec<_>>()});
                }
            }
            json!({"kind":"array","items":items})
        }
        Value::Object(values) if values.contains_key("$undefined") => json!({"kind":"undefined"}),
        Value::Object(values) if values.contains_key("$utf16") => {
            json!({"kind":"string","units":values["$utf16"]})
        }
        Value::Object(values) if values.contains_key("$number_bits") => {
            let bits = values["$number_bits"].as_str().unwrap();
            let n = f64::from_bits(u64::from_str_radix(bits, 16).unwrap());
            let special = if n.is_nan() {
                "nan"
            } else if n.is_sign_positive() {
                "positive_infinity"
            } else {
                "negative_infinity"
            };
            json!({"kind":"number","bits":bits,"special":special})
        }
        Value::Object(values) => {
            json!({"kind":"object","entries":values.iter().map(|(key,value)|json!({"key":key.encode_utf16().collect::<Vec<_>>(),"value":tag(value)})).collect::<Vec<_>>()})
        }
    }
}
/// Project an original-style error result without losing its exact message or owning error code.
pub fn observe(result: Result<Value, WireError>) -> Value {
    match result {
        Ok(value) => json!({"ok":tag(&value)}),
        Err(error) => {
            json!({"error":{"name":"As400Error".encode_utf16().collect::<Vec<_>>(),"message":error.to_string().encode_utf16().collect::<Vec<_>>(),"code":tag(&json!(error.code().as_str()))}})
        }
    }
}
/// Compare JSON numeric representations by their JS f64 bits, without re-encoding an entire tag graph.
pub fn same_value(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => {
            a.as_f64().unwrap().to_bits() == b.as_f64().unwrap().to_bits()
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_value(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, a)| b.get(key).is_some_and(|b| same_value(a, b)))
        }
        _ => left == right,
    }
}
/// Keep failure output to the synthetic case id instead of dumping complete record fixtures.
pub fn assert_outcome(result: Result<Value, WireError>, expected: &Value, id: &str) {
    assert!(
        same_value(&observe(result), expected),
        "outcome mismatch: {id}"
    );
}
/// Convert only an exact nonnegative integer in a requested Rust range; no JS cast is implicit.
pub fn integer(value: &Value) -> u64 {
    let n = value.as_f64().unwrap();
    assert!(
        n.is_finite()
            && n >= 0.0
            && n.fract() == 0.0
            && n < 18446744073709551616.0
            && !(n == 0.0 && n.is_sign_negative())
    );
    n as u64
}
/// Decode a byte from an already classified typed fixture.
pub fn byte(value: &Value) -> u8 {
    u8::try_from(integer(value)).unwrap()
}
/// Decode an unsigned word from an already classified typed fixture.
pub fn word(value: &Value) -> u16 {
    u16::try_from(integer(value)).unwrap()
}
/// Decode an unsigned offset from an already classified typed fixture.
pub fn size(value: &Value) -> usize {
    usize::try_from(integer(value)).unwrap()
}
/// Materialize typed bytes only after each saved value passed its domain check.
pub fn bytes(value: &Value) -> Vec<u8> {
    value.as_array().unwrap().iter().map(byte).collect()
}
/// Preserve own undefined distinctly from null and absence in wrapper observations.
pub fn undefined() -> Value {
    json!({"$undefined":true})
}
