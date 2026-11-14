mod support;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use support::{bytes, cases, observe, restore, same_value, size, undefined, word};
use ts5250_tn5250::telnet::{
    device_name::DeviceNameEnv,
    engine::{AuthToken, TelnetEngine, WireEvent},
    options::{AuthMode, TelnetOptions},
};
use ts5250_tn5250::{AuthOutcome, Resource, UserVar, WireError, WireLimits};
const PREFIX: &[u8] = &[255, 253, 0, 255, 251, 0];
fn u(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}
fn text(value: &Value) -> Vec<u16> {
    if let Some(values) = value.as_array() {
        values.iter().map(word).collect()
    } else {
        value.as_str().map_or_else(
            || {
                value["$utf16"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(word)
                    .collect()
            },
            u,
        )
    }
}
fn string(value: &[u16]) -> Value {
    String::from_utf16(value).map_or_else(|_| json!({"$utf16":value}), |s| json!(s))
}
fn optional(value: &Value) -> Option<Vec<u16>> {
    (!value.is_null() && value.get("$undefined").is_none()).then(|| text(value))
}
fn field<'a>(value: &'a Value, camel: &str, snake: &str) -> &'a Value {
    value
        .get(camel)
        .or_else(|| value.get(snake))
        .unwrap_or(&Value::Null)
}
/// Read only synthetic options; auth selection is explicit for both old callback and typed goals.
fn options(value: &Value, substitute: bool) -> TelnetOptions {
    let mut out = TelnetOptions::new(
        optional(field(value, "terminalType", "terminal_type")).unwrap_or_else(|| u("IBM-3179-2")),
    );
    out.device_name = optional(field(value, "deviceName", "device_name"));
    out.kbd_type = optional(field(value, "kbdType", "kbd_type"));
    out.code_page = field(value, "codePage", "code_page")
        .as_f64()
        .map(|_| u32::try_from(size(field(value, "codePage", "code_page"))).unwrap());
    out.char_set = field(value, "charSet", "char_set")
        .as_f64()
        .map(|_| u32::try_from(size(field(value, "charSet", "char_set"))).unwrap());
    out.send_conf_rec = field(value, "sendConfRec", "send_conf_rec")
        .as_bool()
        .unwrap_or(true);
    out.associated_printer = optional(field(value, "associatedPrinter", "associated_printer"));
    out.retry_device_name = field(value, "deviceNameRetry", "retry_device_name")
        .as_bool()
        .unwrap_or(false);
    let env = field(value, "deviceNameEnv", "device_env");
    out.device_env = DeviceNameEnv {
        printer: env["printer"].as_bool().unwrap_or(false),
        session: optional(field(env, "sessionName", "session")),
        computer: optional(field(env, "computerName", "computer")),
        user: optional(field(env, "userName", "user")),
        start_index: field(env, "startIndex", "start_index")
            .as_f64()
            .map_or(0, |_| {
                u8::try_from(size(field(env, "startIndex", "start_index"))).unwrap()
            }),
        collision_random: field(env, "random", "collision_random").as_f64(),
    };
    if let Some(vars) = field(value, "userVars", "user_vars").as_array() {
        out.user_vars = vars
            .iter()
            .map(|var| UserVar {
                name: text(&var["name"]),
                value: optional(&var["value"]),
                raw: var
                    .get("raw")
                    .filter(|v| !v.is_null() && v.get("$undefined").is_none())
                    .map(bytes),
            })
            .collect();
    }
    if value.get("user").is_some() || value.get("password").is_some() {
        let user = optional(&value["user"]).unwrap_or_default();
        let password = optional(&value["password"]).unwrap_or_default();
        out.auth = if substitute {
            AuthMode::Substitute { user, password }
        } else {
            AuthMode::LegacyCleartext { user, password }
        };
    }
    if let Some(kind) = value["auth"]["kind"].as_str() {
        let user = value["auth"].get("user").map_or_else(Vec::new, text);
        let password = value["auth"].get("password").map_or_else(Vec::new, text);
        out.auth = match kind {
            "None" => AuthMode::None,
            "Substitute" => AuthMode::Substitute { user, password },
            "LegacyCleartext" => AuthMode::LegacyCleartext { user, password },
            _ => panic!("unknown synthetic auth"),
        };
    }
    out
}
fn limits(value: &Value) -> WireLimits {
    let mut out = WireLimits::default();
    macro_rules! set{($($field:ident),+)=>{$(if let Some(value)=value.get(stringify!($field)){out.$field=size(value);})+};}
    set!(
        max_input_bytes,
        max_record_bytes,
        max_subnegotiation_bytes,
        max_auth_stash_bytes,
        max_outgoing_bytes,
        max_events,
        max_config_raw_bytes,
        max_config_text_units,
        max_user_variables,
        max_nvt_output_bytes
    );
    out
}
fn ready() -> AuthOutcome {
    AuthOutcome::Ready {
        client_seed: [0, 1, 2, 3, 255, 5, 6, 7],
        substitute: vec![255, 0, 1, 2, 3, 90],
    }
}
fn state(engine: &TelnetEngine) -> Result<Value, WireError> {
    Ok(
        json!({"deviceName":engine.device_name().map_or_else(undefined,string),"canRetry":engine.can_retry_device_name()?}),
    )
}
/// Original logs retain each transport.send frame; no coalescing or byte rewriting is used here.
fn source_events(
    input: Vec<WireEvent>,
    step: usize,
    events: &mut Vec<Value>,
    tokens: &mut VecDeque<AuthToken>,
) {
    for event in input {
        events.push(match event {
            WireEvent::Send(bytes) => json!({"step":step,"kind":"send","bytes":bytes.as_slice()}),
            WireEvent::Record(bytes) => {
                json!({"step":step,"kind":"record","bytes":bytes.as_slice()})
            }
            WireEvent::NvtText(bytes) => json!({"step":step,"kind":"nvt","bytes":bytes.as_slice()}),
            WireEvent::AuthRequest { token, server_seed } => {
                tokens.push_back(token);
                json!({"step":step,"kind":"auth-request","seed":server_seed.unwrap().to_vec()})
            }
        });
    }
}
/// Promise resolve returns before its microtask mutates naming. Snapshot that caller point explicitly;
/// Rust complete_auth's after-call state is asserted separately, rather than replacing any output event.
fn replay_source(
    case: &Value,
    operations: &mut BTreeMap<String, usize>,
    snapshots: &mut usize,
) -> Value {
    let args = restore(&case["args"]);
    let mut engine = TelnetEngine::new(
        options(&args["options"], args.get("auth").is_some()),
        WireLimits::default(),
    )
    .unwrap();
    let mut events = vec![];
    let mut results = vec![];
    let mut tokens = VecDeque::new();
    for (step, operation) in args["operations"].as_array().unwrap().iter().enumerate() {
        let op = operation["op"].as_str().unwrap();
        *operations.entry(op.to_owned()).or_default() += 1;
        let result = match op {
            "feed" => engine.feed(&bytes(&operation["bytes"])).map(|output| {
                source_events(output, step, &mut events, &mut tokens);
            }),
            "send" => engine
                .send_record(&bytes(&operation["bytes"]))
                .map(|output| {
                    events.push(json!({"step":step,"kind":"send","bytes":output}));
                }),
            "close" => {
                engine.close();
                events.push(json!({"step":step,"kind":"transport-close"}));
                Ok(())
            }
            "resolve" | "reject" => {
                let before = state(&engine);
                *snapshots += 1;
                let token = tokens.pop_front().unwrap();
                let outcome = if op == "resolve" {
                    ready()
                } else {
                    AuthOutcome::Failed {
                        client_seed: [3, 20, 37, 54, 71, 88, 105, 122],
                    }
                };
                let output = engine.complete_auth(token, outcome).unwrap();
                source_events(output, step, &mut events, &mut tokens);
                results.push(json!({"step":step,"outcome":observe(before)}));
                continue;
            }
            _ => panic!("unexpected normal source operation"),
        };
        results.push(json!({"step":step,"outcome":observe(result.and_then(|()|state(&engine)))}));
    }
    json!({"events":events,"results":results,"unhandled":[],"pending":tokens.len()})
}
#[test]
fn every_1451_normal_source_trace_retains_frame_boundaries_and_microtask_snapshot_points() {
    let mut count = 0;
    let mut snapshots = 0;
    let mut operations = BTreeMap::new();
    let mut excluded = BTreeMap::new();
    let mut correction_groups = BTreeMap::new();
    for case in cases("telnet") {
        if case["scope"] != "original_replay" {
            if case["scope"] == "intentional_correction" {
                *correction_groups
                    .entry(case["correction_group"].as_str().unwrap())
                    .or_insert(0usize) += 1;
            }
            *excluded
                .entry(case["scope"].as_str().unwrap())
                .or_insert(0usize) += 1;
            continue;
        }
        let actual = observe(Ok(replay_source(case, &mut operations, &mut snapshots)));
        assert!(
            same_value(&actual, &case["outcome"]),
            "source {}",
            case["id"]
        );
        count += 1;
    }
    assert_eq!(count, 1451);
    assert_eq!(
        excluded,
        BTreeMap::from([("intentional_correction", 659), ("js_observation", 6)])
    );
    // Old outcomes remain saved; these families compare against independent goals below instead.
    assert_eq!(
        correction_groups,
        BTreeMap::from([
            ("sb-control", 559),
            ("option-duplex", 66),
            ("pre-neg-eor", 12),
            ("close-auth", 11),
            ("auth-missing-seed", 9),
            ("nvt-reentrant", 1),
            ("limits", 1)
        ])
    );
    assert_eq!(snapshots, 39);
    assert_eq!(
        operations,
        BTreeMap::from([
            ("feed".to_owned(), 1476),
            ("send".to_owned(), 256),
            ("close".to_owned(), 62),
            ("resolve".to_owned(), 37),
            ("reject".to_owned(), 2)
        ])
    );
}
fn engine() -> TelnetEngine {
    TelnetEngine::new(TelnetOptions::new(u("IBM-3179-2")), WireLimits::default()).unwrap()
}
fn sends(events: &[WireEvent]) -> Vec<u8> {
    events
        .iter()
        .flat_map(|event| {
            if let WireEvent::Send(bytes) = event {
                bytes.as_slice()
            } else {
                &[]
            }
        })
        .copied()
        .collect()
}
fn records(events: &[WireEvent]) -> Vec<Vec<u8>> {
    events
        .iter()
        .filter_map(|event| {
            if let WireEvent::Record(bytes) = event {
                Some(bytes.as_slice().to_vec())
            } else {
                None
            }
        })
        .collect()
}
fn corrections() -> Value {
    serde_json::from_str(include_str!(
        "../../../contracts/tn5250-wire/corrections.json"
    ))
    .unwrap()
}
#[test]
fn all_3070_option_sequences_match_wire_direction_state_and_record_mode() {
    let goals = corrections();
    let family = goals["families"]
        .as_array()
        .unwrap()
        .iter()
        .find(|family| family["id"] == "option_negotiation")
        .unwrap();
    let cases = family["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 3070);
    let mut variants = 0;
    for case in cases {
        for split in 0..=4 {
            let mut engine = engine();
            let mut send = vec![];
            let option = support::byte(&case["input"]["option"]);
            for (index, command) in case["input"]["commands"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
            {
                let frame = [255, support::byte(command), option];
                let chunks: Vec<&[u8]> = if split == 4 {
                    frame.chunks(1).collect()
                } else {
                    vec![&frame[..split], &frame[split..]]
                };
                for chunk in chunks {
                    send.extend(sends(&engine.feed(chunk).unwrap()));
                }
                let (local, remote) = engine.option_state(option);
                assert_eq!(
                    json!({"local":local,"remote":remote}),
                    case["expected"]["accepted_after_each"][index],
                    "{}:{split}:{index}",
                    case["id"]
                );
                assert_eq!(
                    engine.record_mode(),
                    case["expected"]["record_mode_after_each"][index]
                        .as_bool()
                        .unwrap(),
                    "{}:{split}:{index}",
                    case["id"]
                );
            }
            assert_eq!(
                send,
                bytes(&case["expected"]["send_bytes"]),
                "{}:{split}",
                case["id"]
            );
            variants += 1;
        }
    }
    assert_eq!(variants, 15350);
}
#[test]
fn all_265_frames_all_cuts_and_byte_chunks_keep_wire_records_and_continuations() {
    let goals = corrections();
    let family = goals["families"]
        .as_array()
        .unwrap()
        .iter()
        .find(|family| family["id"] == "receive_frames")
        .unwrap();
    let cases = family["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 265);
    let mut split_count = 0;
    let mut eof_count = 0;
    for case in cases {
        let input = bytes(&case["input"]["bytes"]);
        let mut partitions: Vec<Vec<&[u8]>> = (0..=input.len())
            .map(|cut| vec![&input[..cut], &input[cut..]])
            .collect();
        partitions.push(input.chunks(1).collect());
        for chunks in partitions {
            split_count += 1;
            let mut engine = engine();
            let initial = engine.feed(PREFIX).unwrap();
            assert_eq!(initial.len(), 2);
            let mut send = vec![];
            let mut output = vec![];
            for chunk in chunks {
                let events = engine.feed(chunk).unwrap();
                send.extend(sends(&events));
                output.extend(records(&events));
            }
            assert_eq!(
                send,
                bytes(&case["expected"]["send_bytes"]),
                "{}",
                case["id"]
            );
            assert_eq!(json!(output), case["expected"]["records"], "{}", case["id"]);
            // Closing an unfinished SB then EOR observes retained bytes through the public API.
            let continuation = engine.feed(&[255, 240, 255, 239]).unwrap();
            let pending = records(&continuation).last().cloned().unwrap_or_default();
            assert_eq!(
                pending,
                bytes(&case["expected"]["pending_record_bytes"]),
                "{}",
                case["id"]
            );
        }
        for cut in 0..=input.len() {
            eof_count += 1;
            let mut engine = engine();
            engine.feed(PREFIX).unwrap();
            engine.feed(&input[..cut]).unwrap();
            engine.close();
            assert!(matches!(engine.feed(&input[cut..]), Err(WireError::Closed)));
            assert!(matches!(engine.send_record(&[]), Err(WireError::Closed)));
        }
    }
    assert_eq!((split_count, eof_count), (2147, 1882));
}
#[test]
fn actual_acs_256_sb_commands_match_reply_and_retained_data_effect() {
    let goal: Value = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261114-native-tn5250-wire/acs-sb-observations.json"
    ))
    .unwrap();
    let observations = goal["observations"].as_array().unwrap();
    assert_eq!(observations.len(), 256);
    let mut variants = 0;
    for case in observations {
        let input = bytes(&case["input"]);
        let mut partitions: Vec<Vec<&[u8]>> = (0..=input.len())
            .map(|cut| vec![&input[..cut], &input[cut..]])
            .collect();
        partitions.push(input.chunks(1).collect());
        for chunks in partitions {
            let mut engine = engine();
            engine.feed(&bytes(&goal["prefix"])).unwrap();
            let mut send = vec![];
            for chunk in chunks {
                send.extend(sends(&engine.feed(chunk).unwrap()));
            }
            let hex: String = send.iter().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(hex, case["response"].as_str().unwrap(), "{}", case["id"]);
            assert_eq!(case["error"], "");
            let after = engine.feed(&[255, 239]).unwrap();
            let pending = records(&after).last().cloned().unwrap_or_default();
            let expected = case["events"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|event| {
                    let value = event.as_str().unwrap().strip_prefix("data:").unwrap();
                    (0..value.len())
                        .step_by(2)
                        .map(|i| u8::from_str_radix(&value[i..i + 2], 16).unwrap())
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            assert_eq!(pending, expected, "{}", case["id"]);
            variants += 1;
        }
    }
    assert_eq!(variants, 2816);
}

/// Only independent goals already combining consecutive Send frames use this explicit comparison view.
/// The engine and original traces retain separate frame events; budget tests inspect those actual counts.
fn coalesce_adjacent_sends(events: Vec<Value>) -> Value {
    let mut out: Vec<Value> = vec![];
    for event in events {
        if event["kind"] == "Send" && out.last().is_some_and(|last| last["kind"] == "Send") {
            out.last_mut().unwrap()["bytes"]
                .as_array_mut()
                .unwrap()
                .extend(event["bytes"].as_array().unwrap().iter().cloned());
        } else {
            out.push(event);
        }
    }
    json!(out)
}
fn event_values(
    events: &[WireEvent],
    name: &str,
    counters: &mut BTreeMap<String, usize>,
    tokens: &mut BTreeMap<String, AuthToken>,
) -> Vec<Value> {
    events
        .iter()
        .map(|event| match event {
            WireEvent::Send(bytes) => json!({"kind":"Send","bytes":bytes.as_slice()}),
            WireEvent::Record(bytes) => json!({"kind":"Record","bytes":bytes.as_slice()}),
            WireEvent::NvtText(bytes) => json!({"kind":"NvtText","bytes":bytes.as_slice()}),
            WireEvent::AuthRequest { token, server_seed } => {
                let counter = counters.entry(name.to_owned()).or_default();
                let label = format!("{name}{counter}");
                *counter += 1;
                tokens.insert(label.clone(), token.clone());
                json!({"kind":"AuthRequest","token_label":label,"server_seed":server_seed})
            }
        })
        .collect()
}
fn error_value(error: &WireError) -> Value {
    match error {
        WireError::Closed => json!({"kind":"Closed"}),
        WireError::StaleAuth => json!({"kind":"StaleAuth"}),
        WireError::InvalidConfig { .. } => json!({"kind":"InvalidConfig"}),
        WireError::LimitExceeded { resource, .. } => {
            json!({"kind":"LimitExceeded","resource":format!("{resource:?}")})
        }
        WireError::Base(error) => {
            assert_eq!(error.code(), ts5250_base::errors::ErrorCode::ProtocolError);
            json!({"kind":"ProtocolError"})
        }
    }
}
fn auth_outcome(value: &Value) -> AuthOutcome {
    let client_seed: [u8; 8] = bytes(&value["client_seed"]).try_into().unwrap();
    match value["kind"].as_str().unwrap() {
        "Ready" => AuthOutcome::Ready {
            client_seed,
            substitute: bytes(&value["substitute"]),
        },
        "Failed" => AuthOutcome::Failed { client_seed },
        _ => panic!("unknown synthetic outcome"),
    }
}
fn event_kind(event: &WireEvent) -> &'static str {
    match event {
        WireEvent::Send(_) => "Send",
        WireEvent::Record(_) => "Record",
        WireEvent::NvtText(_) => "NvtText",
        WireEvent::AuthRequest { .. } => "AuthRequest",
    }
}
/// Goal properties are asserted directly; unrecognized operations/properties fail instead of being skipped.
fn run_steps(case: &Value) {
    let mut engines = BTreeMap::new();
    let mut selected = "a".to_owned();
    let mut tokens: BTreeMap<String, AuthToken> = BTreeMap::new();
    let mut counters = BTreeMap::new();
    let mut batch: Vec<WireEvent> = vec![];
    for step in case["steps"].as_array().unwrap() {
        let mut observed = serde_json::Map::new();
        let mut failure = None;
        let op = step["op"].as_str().unwrap();
        match op {
            "new" => {
                selected = step["engine"].as_str().unwrap_or("a").to_owned();
                let result =
                    TelnetEngine::new(options(&step["options"], false), limits(&step["limits"]));
                match result {
                    Ok(engine) => {
                        engines.insert(selected.clone(), engine);
                    }
                    Err(error) => failure = Some(error),
                }
            }
            "select_engine" => {
                selected = step["engine"].as_str().unwrap().to_owned();
                assert!(engines.contains_key(&selected));
            }
            "feed" | "complete_auth" => {
                let engine = engines.get_mut(&selected).unwrap();
                let result = if op == "feed" {
                    engine.feed(&bytes(&step["bytes"]))
                } else {
                    engine.complete_auth(
                        tokens[step["token_label"].as_str().unwrap()].clone(),
                        auth_outcome(&step["outcome"]),
                    )
                };
                match result {
                    Ok(events) => {
                        let view = event_values(&events, &selected, &mut counters, &mut tokens);
                        observed.insert("events".to_owned(), coalesce_adjacent_sends(view));
                        batch = events;
                    }
                    Err(error) => {
                        failure = Some(error);
                        batch.clear();
                    }
                }
            }
            "send_record" => match engines[&selected].send_record(&bytes(&step["bytes"])) {
                Ok(bytes) => {
                    observed.insert("bytes".to_owned(), json!(bytes));
                }
                Err(error) => failure = Some(error),
            },
            "close" => engines.get_mut(&selected).unwrap().close(),
            "send_failed" => engines.get_mut(&selected).unwrap().send_failed(),
            "dispatch" => {
                let mut handled = vec![];
                let mut discarded = vec![];
                for event in std::mem::take(&mut batch) {
                    if engines[&selected].is_closed() {
                        discarded.push(event_kind(&event));
                        continue;
                    }
                    handled.push(event_kind(&event));
                    if matches!(event, WireEvent::Record(_)) && step["on_record"] == "close" {
                        engines.get_mut(&selected).unwrap().close();
                    }
                }
                observed.insert("handled_event_kinds".to_owned(), json!(handled));
                observed.insert("discarded_event_kinds".to_owned(), json!(discarded));
            }
            _ => panic!("unhandled engine goal operation: {op}"),
        }
        if let Some(error) = failure {
            observed.insert("error".to_owned(), error_value(&error));
        }
        if let Some(engine) = engines.get(&selected) {
            observed.insert("closed".to_owned(), json!(engine.is_closed()));
        }
        for (key, expected) in step["expected"].as_object().unwrap() {
            let actual = observed
                .get(key)
                .unwrap_or_else(|| panic!("missing goal property {}:{op}:{key}", case["id"]));
            if key == "error" {
                for (field, expected) in expected.as_object().unwrap() {
                    assert_eq!(
                        &actual[field], expected,
                        "{}:{op}:error:{field}",
                        case["id"]
                    );
                }
            } else {
                assert_eq!(actual, expected, "{}:{op}:{key}", case["id"]);
            }
        }
    }
}
#[test]
fn independent_mode_auth_frame_and_engine_resource_steps_keep_order_and_fatal_atomicity() {
    let goals = corrections();
    let mut inventory = BTreeMap::new();
    for family in goals["families"].as_array().unwrap() {
        let id = family["id"].as_str().unwrap();
        if !matches!(
            id,
            "mode_boundaries"
                | "frame_continuation"
                | "authentication_lifetime"
                | "resource_and_dispatch_safety"
        ) {
            continue;
        }
        for case in family["cases"].as_array().unwrap() {
            if case["steps"]
                .as_array()
                .unwrap()
                .iter()
                .any(|step| matches!(step["op"].as_str().unwrap(), "nvt" | "build_record"))
            {
                continue;
            }
            run_steps(case);
            *inventory.entry(id).or_insert(0usize) += 1;
        }
    }
    assert_eq!(
        inventory,
        BTreeMap::from([
            ("mode_boundaries", 14),
            ("frame_continuation", 2),
            ("authentication_lifetime", 9),
            ("resource_and_dispatch_safety", 15)
        ])
    );
}
#[test]
fn complete_auth_returns_updated_getter_and_retains_frame_count_semantics() {
    let opts = options(
        &json!({"device_name":[68,61],"auth":{"kind":"Substitute","user":[85],"password":[80]}}),
        false,
    );
    let mut engine = TelnetEngine::new(opts, WireLimits::default()).unwrap();
    assert_eq!(engine.device_name(), Some(&[68, 61][..]));
    let events = engine.feed(&[255, 250, 39, 1, 3, 255, 240]).unwrap();
    let token = match &events[0] {
        WireEvent::AuthRequest { token, .. } => token.clone(),
        _ => panic!(),
    };
    engine.complete_auth(token, ready()).unwrap();
    assert_eq!(engine.device_name(), Some(&[68, 48][..]));
    let events = engine.feed(PREFIX).unwrap();
    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|event| matches!(event, WireEvent::Send(_)))
    );
    let mut limited = TelnetEngine::new(
        TelnetOptions::new(u("T")),
        WireLimits {
            max_events: 1,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(matches!(
        limited.feed(PREFIX),
        Err(WireError::LimitExceeded {
            resource: Resource::Events,
            limit: 1
        })
    ));
    assert!(limited.is_closed());
}

/// Full engine framing also preserves the T6 payload owner's independent seed/name/UTF16 targets.
#[test]
fn independent_env_and_unicode_targets_survive_full_engine_framing() {
    let goals = corrections();
    let mut inventory = BTreeMap::new();
    for family in goals["families"].as_array().unwrap() {
        let id = family["id"].as_str().unwrap();
        if !matches!(id, "environment_information_preservation" | "unicode_wire") {
            continue;
        }
        for case in family["cases"].as_array().unwrap() {
            let input = &case["input"];
            let (opts, request) = if id == "environment_information_preservation" {
                let opts = options(&input["options"], false);
                let mut request = vec![255, 250];
                for byte in bytes(&input["environment_request"]) {
                    request.push(byte);
                    if byte == 255 {
                        request.push(byte);
                    }
                }
                request.extend_from_slice(&[255, 240]);
                (opts, request)
            } else {
                let mut opts = TelnetOptions::new(u("IBM-3179-2"));
                opts.send_conf_rec = false;
                let value = text(&input["value"]);
                match input["field"].as_str().unwrap() {
                    "terminal" => opts.terminal_type = value,
                    "device" => opts.device_name = Some(value),
                    "associated" => opts.associated_printer = Some(value),
                    _ => panic!("unknown unicode field"),
                };
                (opts, bytes(&input["request_bytes"]))
            };
            let mut engine = TelnetEngine::new(opts, WireLimits::default()).unwrap();
            let events = engine.feed(&request).unwrap();
            assert_eq!(
                sends(&events),
                bytes(&case["expected"]["send_bytes"]),
                "{}",
                case["id"]
            );
            *inventory.entry(id).or_insert(0usize) += 1;
        }
    }
    assert_eq!(
        inventory,
        BTreeMap::from([
            ("environment_information_preservation", 4),
            ("unicode_wire", 9)
        ])
    );
}
#[test]
fn accumulated_environment_refusal_reports_configured_limit_not_internal_headroom() {
    let mut options = TelnetOptions::new(u("T"));
    options.send_conf_rec = false;
    let mut engine = TelnetEngine::new(
        options,
        WireLimits {
            max_outgoing_bytes: 15,
            ..Default::default()
        },
    )
    .unwrap();
    let request = [
        255, 253, 3, 255, 250, 39, 1, 3, 68, 69, 86, 78, 65, 77, 69, 255, 240,
    ];
    assert!(matches!(
        engine.feed(&request),
        Err(WireError::LimitExceeded {
            resource: Resource::OutgoingBytes,
            limit: 15
        })
    ));
    assert!(engine.is_closed());
}

/// D2 removes the original whole/split EOR special case and the old callback's IAC-state reentry loss.
#[test]
fn unnegotiated_eor_and_caller_reentry_keep_text_without_inventing_records() {
    let input = [65, 66, 255, 239];
    let mut partitions: Vec<Vec<&[u8]>> = (0..=input.len())
        .map(|cut| vec![&input[..cut], &input[cut..]])
        .collect();
    partitions.push(input.chunks(1).collect());
    for chunks in partitions {
        let mut engine = engine();
        let mut text = vec![];
        for chunk in chunks {
            for event in engine.feed(chunk).unwrap() {
                match event {
                    WireEvent::NvtText(bytes) => text.extend_from_slice(bytes.as_slice()),
                    _ => panic!("unnegotiated EOR produced non-text event"),
                }
            }
        }
        assert_eq!(text, vec![65, 66]);
    }
    let mut engine = engine();
    let batch = engine.feed(&[65, 255, 253, 3, 66]).unwrap();
    assert_eq!(
        batch.iter().map(event_kind).collect::<Vec<_>>(),
        vec!["NvtText", "Send", "NvtText"]
    );
    let nested = engine.feed(&[90]).unwrap();
    assert!(matches!(&nested[0],WireEvent::NvtText(bytes)if bytes.as_slice()==[90]));
    assert!(matches!(&batch[0],WireEvent::NvtText(bytes)if bytes.as_slice()==[65]));
}
