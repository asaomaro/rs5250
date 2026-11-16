//! RAM-only verification adapter: public masked screen digests are not a product API or a screen export.
//! Domain-separated SHA256 uses physical cells, with every declared field masked, including bypass/output fields.
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::io::{self, Read, Write};
use ts5250_tn5250::{
    datastream::{
        DisplayConfig, DisplayState, apply::Progress, effects::Effect, error::DisplayError,
        limits::DisplayLimits,
    },
    protocol::gds,
    screen::{
        limits::ScreenLimits,
        model::{PublicContent, Screen},
    },
    terminal_type::ScreenSize,
};
const INPUT_LIMIT: usize = 1_048_576;
const OUTPUT_LIMIT: usize = 8_388_608;
const STEP_LIMIT: usize = 4096;
const RECORD_LIMIT: usize = 65535;
const DOMAIN: &[u8] = b"ts5250-display-public-v1\0";
type Result<T> = std::result::Result<T, ()>;
/// Only explicitly supplied records and acknowledgements may advance the pure display owner.
enum Step {
    Record(Vec<u8>),
    Ack,
}
/// Parsed configuration cannot carry a file, endpoint, credential, label or output path.
struct Input {
    config: DisplayConfig,
    steps: Vec<Step>,
}
/// Unknown properties never become ignored configuration or silently misspelled operations.
fn object<'a>(value: &'a Value, allowed: &[&str]) -> Result<&'a Map<String, Value>> {
    let map = value.as_object().ok_or(())?;
    if map.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(());
    }
    Ok(map)
}
/// Integer domains reject floats, negative zero, negative integers and out-of-range numbers.
fn integer(value: Option<&Value>, max: u64) -> Result<u64> {
    value
        .and_then(Value::as_u64)
        .filter(|&n| n <= max)
        .ok_or(())
}
/// The JSON reader rejects duplicate keys at every depth rather than silently replacing an earlier operation.
struct Strict(Value);
impl<'de> serde::Deserialize<'de> for Strict {
    /// The existing JSON recursion and stdin byte limits also bound this visitor's memory and stack.
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Strict;
            /// Keep deserializer context fixed rather than including submitted data.
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("bounded verification JSON")
            }
            /// Preserve the JSON boolean domain for later schema checks.
            fn visit_bool<E: serde::de::Error>(self, v: bool) -> std::result::Result<Strict, E> {
                Ok(Strict(Value::Bool(v)))
            }
            /// Preserve signed integers so negative values remain rejectable.
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> std::result::Result<Strict, E> {
                Ok(Strict(Value::Number(v.into())))
            }
            /// Preserve exact unsigned integers without a floating conversion.
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> std::result::Result<Strict, E> {
                Ok(Strict(Value::Number(v.into())))
            }
            /// Keep JSON floats distinct from integer-only schema domains.
            fn visit_f64<E: serde::de::Error>(self, v: f64) -> std::result::Result<Strict, E> {
                serde_json::Number::from_f64(v)
                    .map(|n| Strict(Value::Number(n)))
                    .ok_or_else(|| E::custom("invalid verification number"))
            }
            /// Copy only within the global bounded stdin representation.
            fn visit_str<E: serde::de::Error>(self, v: &str) -> std::result::Result<Strict, E> {
                Ok(Strict(Value::String(v.to_owned())))
            }
            /// Move owned strings without another input-sized copy.
            fn visit_string<E: serde::de::Error>(
                self,
                v: String,
            ) -> std::result::Result<Strict, E> {
                Ok(Strict(Value::String(v)))
            }
            /// Retain null as a distinct rejected schema shape.
            fn visit_unit<E: serde::de::Error>(self) -> std::result::Result<Strict, E> {
                Ok(Strict(Value::Null))
            }
            /// Do not substitute an absent value for a required property.
            fn visit_none<E: serde::de::Error>(self) -> std::result::Result<Strict, E> {
                Ok(Strict(Value::Null))
            }
            /// The byte and recursion limits bound all nested input arrays.
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Strict, A::Error> {
                let mut values = Vec::new();
                while let Some(Strict(value)) = seq.next_element()? {
                    values.push(value);
                }
                Ok(Strict(Value::Array(values)))
            }
            /// Detect duplicates before consuming another value or replacing an earlier operation.
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Strict, A::Error> {
                let mut values = Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if values.contains_key(&key) {
                        return Err(serde::de::Error::custom("duplicate verification property"));
                    }
                    let Strict(value) = map.next_value()?;
                    values.insert(key, value);
                }
                Ok(Strict(Value::Object(values)))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}
/// Validate the complete bounded operation list before a single library operation or output emission.
fn parse(bytes: &[u8]) -> Result<Input> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let Strict(value) =
        <Strict as serde::Deserialize>::deserialize(&mut deserializer).map_err(|_| ())?;
    deserializer.end().map_err(|_| ())?;
    let map = object(&value, &["version", "ccsid", "alternate", "steps"])?;
    if integer(map.get("version"), 1)? != 1 {
        return Err(());
    }
    let ccsid = integer(map.get("ccsid"), u64::from(u32::MAX))? as u32;
    if !matches!(ccsid, 37 | 273 | 930 | 939 | 1399) {
        return Err(());
    }
    let alternate = match integer(map.get("alternate"), 5)? {
        2 => ScreenSize::Size24x80,
        5 => ScreenSize::Size27x132,
        _ => return Err(()),
    };
    let values = map
        .get("steps")
        .and_then(Value::as_array)
        .filter(|v| v.len() <= STEP_LIMIT)
        .ok_or(())?;
    let mut steps = Vec::with_capacity(values.len());
    for value in values {
        let map = object(value, &["record", "ack"])?;
        if map.len() != 1 {
            return Err(());
        }
        if let Some(value) = map.get("record") {
            let values = value
                .as_array()
                .filter(|v| v.len() <= RECORD_LIMIT)
                .ok_or(())?;
            let mut bytes = Vec::with_capacity(values.len());
            for value in values {
                bytes.push(integer(Some(value), 255)? as u8);
            }
            steps.push(Step::Record(bytes));
        } else if map.get("ack") == Some(&Value::Bool(true)) {
            steps.push(Step::Ack);
        } else {
            return Err(());
        }
    }
    Ok(Input {
        config: DisplayConfig { ccsid, alternate },
        steps,
    })
}
/// Counting serialized bytes avoids allocating a huge per-step JSON string before the shared output bound is checked.
struct Count(usize);
impl Write for Count {
    /// Checked accumulation cannot wrap a large metadata object into an apparently small output.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self
            .0
            .checked_add(bytes.len())
            .ok_or(io::ErrorKind::InvalidData)?;
        Ok(bytes.len())
    }
    /// No external stream exists during the exact count pass.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
/// One job retains at most one bounded JSON output buffer; stdout remains untouched until all steps finish.
struct Output(Vec<u8>);
impl Output {
    /// Fixed framing is checked before Vec may grow.
    fn raw(&mut self, bytes: &[u8]) -> Result<()> {
        if self
            .0
            .len()
            .checked_add(bytes.len())
            .is_none_or(|n| n > OUTPUT_LIMIT)
        {
            return Err(());
        }
        self.0.extend_from_slice(bytes);
        Ok(())
    }
    /// Immutable metadata is counted and serialized from the same value, with no second full serialized allocation.
    fn value(&mut self, value: &Value) -> Result<()> {
        let mut count = Count(0);
        serde_json::to_writer(&mut count, value).map_err(|_| ())?;
        if self
            .0
            .len()
            .checked_add(count.0)
            .is_none_or(|n| n > OUTPUT_LIMIT)
        {
            return Err(());
        }
        serde_json::to_writer(&mut self.0, value).map_err(|_| ())
    }
}
/// Canonicalization uses public ownership only; no raw bytes or private display plane is read.
fn summary(screen: &Screen) -> Result<Value> {
    let snapshot = screen.snapshot(&ScreenLimits::default()).map_err(|_| ())?;
    let cells = snapshot.cells();
    let mut mask: Vec<bool> = cells
        .iter()
        .map(|c| matches!(c.content, PublicContent::Blank) || c.attribute.non_display())
        .collect();
    for field in snapshot.fields() {
        let end = field
            .start
            .checked_add(field.len)
            .filter(|&end| end <= mask.len())
            .ok_or(())?;
        mask.get_mut(field.start..end).ok_or(())?.fill(true);
    }
    let mut one = true;
    for (at, cell) in cells.iter().enumerate() {
        match cell.content {
            PublicContent::Glyph { columns, .. } => {
                let width = columns.count();
                if width != 1 {
                    one = false;
                }
                let end = at
                    .checked_add(width)
                    .filter(|&end| end <= cells.len())
                    .ok_or(())?;
                if mask[at..end].iter().any(|&hidden| hidden) {
                    mask[at..end].fill(true);
                }
            }
            PublicContent::Trail => one = false,
            _ => (),
        }
    }
    let geometry = snapshot.geometry();
    let mut digest = Sha256::new();
    digest.update(DOMAIN);
    digest.update(
        u16::try_from(geometry.rows())
            .map_err(|_| ())?
            .to_be_bytes(),
    );
    digest.update(
        u16::try_from(geometry.cols())
            .map_err(|_| ())?
            .to_be_bytes(),
    );
    let mut nonblank = 0usize;
    let mut masked = 0usize;
    for (cell, hidden) in cells.iter().zip(mask) {
        let scalar = if hidden {
            masked += 1;
            32
        } else {
            match cell.content {
                PublicContent::Glyph { ch, .. } => u32::from(ch),
                PublicContent::Control(7) => 127,
                PublicContent::Control(0x1c) => 42,
                PublicContent::Control(0x1e) => 59,
                _ => 32,
            }
        };
        if scalar != 32 {
            nonblank += 1;
        }
        digest.update(scalar.to_be_bytes());
    }
    let digest = digest.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        write!(&mut hex, "{byte:02x}").map_err(|_| ())?;
    }
    Ok(
        json!({"rows":geometry.rows(),"cols":geometry.cols(),"field_count":snapshot.fields().len(),"masked_cells":masked,"one_columns_only":one,"nonblank_unmasked_cells":nonblank,"text_digest":hex}),
    )
}
/// Errors reveal only a fixed classification, never formatting an operand, body, unit, query or dynamic cause.
fn error(error: DisplayError) -> (&'static str, bool) {
    match error {
        DisplayError::ContinuationFailed { .. } => ("continuation_failed", true),
        DisplayError::Busy => ("busy", false),
        DisplayError::NotAwaitingMessage => ("not_awaiting_message", false),
        DisplayError::Encoding => ("encoding", false),
        DisplayError::ReplyCapacity => ("reply_capacity", false),
        DisplayError::InvalidFrame => ("invalid_frame", false),
        DisplayError::InvalidSavedPayload => ("invalid_saved_payload", false),
        DisplayError::MalformedRecord => ("malformed_record", false),
        DisplayError::Truncated { .. } => ("truncated", false),
        DisplayError::InvalidAddress { .. } => ("invalid_address", false),
        DisplayError::InvalidOrder { .. } => ("invalid_order", false),
        DisplayError::InvalidField { .. } => ("invalid_field", false),
        DisplayError::UnsupportedFeature(_) => ("unsupported", false),
        DisplayError::Screen(_) => ("screen", false),
        DisplayError::Limit { .. } => ("limit", false),
    }
}
/// Effect metadata counts actual owned outputs without serializing any private reply payload.
fn effects(values: &[Effect]) -> Value {
    let mut send = 0;
    let mut send_bytes = 0;
    let mut queries = 0;
    let mut alarms = 0;
    let mut messages = 0;
    let mut errors = 0;
    for value in values {
        match value {
            Effect::SendRecord(bytes) => {
                send += 1;
                send_bytes += bytes.as_slice().len();
            }
            Effect::QueryRequest(_) => queries += 1,
            Effect::Alarm => alarms += 1,
            Effect::MessageWaiting(_) => messages += 1,
            Effect::ErrorMessage(_) => errors += 1,
        }
    }
    json!({"send_records":send,"send_bytes":send_bytes,"query_requests":queries,"alarms":alarms,"message_transitions":messages,"error_transitions":errors})
}
/// Startup belongs to Session; routing opcode0 out never counts it as successful display application.
fn run(input: Input) -> Result<Vec<u8>> {
    let mut state = DisplayState::new(input.config, DisplayLimits::default()).map_err(|_| ())?;
    let mut out = Output(Vec::new());
    out.raw(b"{\"version\":1,\"ok\":true,\"results\":[")?;
    let mut closed = false;
    for (index, step) in input.steps.into_iter().enumerate() {
        if index != 0 {
            out.raw(b",")?;
        }
        let value = if closed {
            json!({"index":index,"status":"closed"})
        } else {
            let result = match step {
                Step::Record(bytes) => match gds::parse_record(&bytes) {
                    Ok(record) if record.opcode == 0 => {
                        out.value(&json!({"index":index,"status":"startup","route":"startup"}))?;
                        continue;
                    }
                    _ => state.apply_record(&bytes),
                },
                Step::Ack => state.acknowledge_message(),
            };
            match result {
                Ok(applied) => {
                    let mut value = summary(&applied.screen)?;
                    let map = value.as_object_mut().ok_or(())?;
                    map.insert("index".into(), json!(index));
                    map.insert("status".into(), json!("applied"));
                    map.insert(
                        "progress".into(),
                        json!(match applied.progress {
                            Progress::Complete => "complete",
                            Progress::AwaitingMessageAck => "awaiting_message_ack",
                            Progress::AwaitingSystemRequestResponse =>
                                "awaiting_system_request_response",
                        }),
                    );
                    map.insert("effects".into(), effects(&applied.effects));
                    value
                }
                Err(cause) => {
                    let (kind, fatal) = error(cause);
                    closed = fatal;
                    json!({"index":index,"status":if fatal{"fatal"}else{"error"},"error":kind})
                }
            }
        };
        out.value(&value)?;
    }
    out.raw(b"]}")?;
    Ok(out.0)
}
/// A single final write prevents malformed input or an output bound failure from leaking a partial successful receipt.
fn main() {
    if execute().is_err() {
        let _ = io::stderr().write_all(b"display_probe: invalid verification input\n");
        std::process::exit(2);
    }
}
/// stdin is the only input channel; arguments, paths, environment, network and clocks are not supported.
fn execute() -> Result<()> {
    if std::env::args_os().len() != 1 {
        return Err(());
    }
    let mut bytes = Vec::new();
    io::stdin()
        .lock()
        .take((INPUT_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| ())?;
    if bytes.len() > INPUT_LIMIT {
        return Err(());
    }
    let output = run(parse(&bytes)?)?;
    io::stdout().lock().write_all(&output).map_err(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ts5250_tn5250::screen::{
        attributes::DisplayAttribute,
        field::{ContinuedSegment, DbcsType, Ffw, FieldSpec, Progression},
        geometry::Geometry,
        model::{CellContent, CellSpec, Columns, NavigationState, RawGlyph},
    };
    /// A bypass declaration must be masked exactly like an editable field, including partial physical-span overlap.
    fn field(start: usize) -> FieldSpec {
        FieldSpec {
            start,
            len: 1,
            input_len: 1,
            ffw: Ffw::new(0x6000),
            attribute: DisplayAttribute::default(),
            dbcs: DbcsType::None,
            continued: ContinuedSegment::None,
            progress: Progression::None,
            unicode: None,
            max_return_bytes: None,
            self_check: None,
        }
    }
    /// Frozen independently computed Python SHA256 verifies the physical-cell framing, masks, domain and endianness.
    #[test]
    fn digest_masks_all_fields_hidden_cells_and_entire_two_four_spans() {
        let limits = ScreenLimits::default();
        let attr = DisplayAttribute::default();
        let mut cells = vec![
            CellSpec {
                content: CellContent::Null,
                attribute: attr
            };
            12
        ];
        for (at, ch, columns) in [
            (0, 'A', Columns::One),
            (1, '漢', Columns::Two),
            (3, 'B', Columns::One),
            (4, '𠀋', Columns::Four),
            (8, 'C', Columns::One),
            (9, '秘', Columns::One),
        ] {
            cells[at] = CellSpec {
                content: CellContent::Glyph {
                    ch,
                    columns,
                    raw: RawGlyph::new(&[193]).unwrap(),
                },
                attribute: if at == 9 {
                    DisplayAttribute::new(39).unwrap()
                } else {
                    attr
                },
            };
        }
        for at in [2, 5, 6, 7] {
            cells[at].content = CellContent::Trail;
        }
        let fields = vec![field(2), field(5)];
        assert!(fields.iter().all(|f| f.ffw.bypass()));
        let screen = Screen::new(
            Geometry::new(1, 12, &limits).unwrap(),
            cells,
            fields,
            NavigationState::default(),
            &limits,
        )
        .unwrap();
        let result = summary(&screen).unwrap();
        assert_eq!(
            result["text_digest"],
            "b9893cd496e81779b8e7eb51a9f513f7086f5ec475e4997a06b4117022f0a5bd"
        );
        assert_eq!(result["masked_cells"], 7);
        assert_eq!(result["nonblank_unmasked_cells"], 3);
        assert_eq!(result["one_columns_only"], false);
        let serialized = result.to_string();
        assert!(
            !serialized.contains('秘') && !serialized.contains('漢') && !serialized.contains('𠀋')
        );
    }
    /// Strict numeric and object boundaries cannot silently change the selected record or acknowledgement.
    #[test]
    fn schema_rejects_duplicate_keys_unknown_properties_and_numeric_aliases() {
        for input in [
            r#"{"version":1,"version":1,"ccsid":37,"alternate":2,"steps":[]}"#,
            r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[],"record":[]}] }"#,
            r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"ack":true,"ack":true}] }"#,
            r#"{"version":1.0,"ccsid":37,"alternate":2,"steps":[]}"#,
            r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[-0]}]}"#,
            r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[1.0]}]}"#,
            r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[256]}]}"#,
            r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"ack":false}]}"#,
            r#"{"version":1,"ccsid":37,"alternate":2,"steps":[{"ack":true,"record":[]}]}"#,
            r#"{"version":1,"ccsid":37,"alternate":2,"steps":[],"path":"never-read"}"#,
            r#"{"version":1,"ccsid":37,"alternate":2,"steps":[]}{}"#,
        ] {
            assert!(parse(input.as_bytes()).is_err());
        }
    }
    /// A complete serialization is rejected before it can append a partial value to the shared job output.
    #[test]
    fn output_limit_checks_exact_bytes_before_serialization() {
        let mut out = Output(Vec::new());
        out.raw(&vec![b' '; OUTPUT_LIMIT]).unwrap();
        assert!(out.raw(b"x").is_err());
        assert_eq!(out.0.len(), OUTPUT_LIMIT);
        let mut out = Output(Vec::new());
        assert!(out.value(&Value::String("x".repeat(OUTPUT_LIMIT))).is_err());
        assert!(out.0.is_empty());
    }
    /// Startup routing has no digest or application receipt; malformed startup-shaped input remains a typed rejection.
    #[test]
    fn startup_is_routed_and_malformed_zero_is_never_applied() {
        let good = gds::build_record(0, &[0x12], gds::RecordOptions::default()).unwrap();
        let bytes=serde_json::to_vec(&json!({"version":1,"ccsid":37,"alternate":2,"steps":[{"record":good},{"record":[0,10,0,0,0,0,0,0,0,0]}]})).unwrap();
        let out: Value = serde_json::from_slice(&run(parse(&bytes).unwrap()).unwrap()).unwrap();
        assert_eq!(out["results"][0]["status"], "startup");
        assert!(out["results"][0].get("text_digest").is_none());
        assert_eq!(out["results"][1]["status"], "error");
    }
}
