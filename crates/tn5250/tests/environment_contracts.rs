mod support;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use support::{assert_outcome, bytes, cases, observe, restore, size, undefined};
use ts5250_tn5250::model::AuthOutcome;
use ts5250_tn5250::telnet::environment::{EnvPlan, EnvVar, answer_env_send, server_seed_of};
use ts5250_tn5250::telnet::options::{AuthMode, PreparedAuthKind, PreparedOptions, TelnetOptions};
use ts5250_tn5250::{Resource, UserVar, WireError, WireLimits};
fn utf16(v: &Value) -> Vec<u16> {
    v.as_str().map_or_else(
        || {
            v["$utf16"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
                .collect()
        },
        |s| s.encode_utf16().collect(),
    )
}
fn opt(v: &Value) -> Option<Vec<u16>> {
    (!v.is_null() && v.get("$undefined").is_none()).then(|| utf16(v))
}
fn string(v: &[u16]) -> Value {
    String::from_utf16(v).map_or_else(|_| json!({"$utf16":v}), |s| json!(s))
}
fn u(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn plan(request: Vec<u8>) -> EnvPlan {
    EnvPlan::new(request, &WireLimits::default()).unwrap()
}
/// 固定された完全SB観測だけをpure APIへ写す。Telnet受信state/分割/asyncはT7が検証する。
fn unframe(wire: &[u8]) -> Vec<u8> {
    assert!(wire.starts_with(&[255, 250]) && wire.ends_with(&[255, 240]));
    let mut out = vec![];
    let mut i = 2;
    while i < wire.len() - 2 {
        let b = wire[i];
        out.push(b);
        i += 1;
        if b == 255 {
            assert_eq!(wire[i], 255);
            i += 1;
        }
    }
    out
}
fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = vec![255, 250];
    for b in payload {
        out.push(*b);
        if *b == 255 {
            out.push(*b);
        }
    }
    out.extend([255, 240]);
    out
}
fn options(v: &Value) -> TelnetOptions {
    let mut options =
        TelnetOptions::new(v.get("terminalType").map_or_else(|| u("IBM-3179-2"), utf16));
    options.device_name = opt(&v["deviceName"]);
    options.kbd_type = opt(&v["kbdType"]);
    options.code_page = v.get("codePage").map(|v| u32::try_from(size(v)).unwrap());
    options.char_set = v.get("charSet").map(|v| u32::try_from(size(v)).unwrap());
    options.associated_printer = opt(&v["associatedPrinter"]);
    options.send_conf_rec = v["sendConfRec"].as_bool().unwrap_or(true);
    if v.get("user").is_some() || v.get("password").is_some() {
        options.auth = AuthMode::LegacyCleartext {
            user: opt(&v["user"]).unwrap_or_default(),
            password: opt(&v["password"]).unwrap_or_default(),
        };
    }
    if let Some(vars) = v["userVars"].as_array() {
        options.user_vars = vars
            .iter()
            .map(|var| UserVar {
                name: utf16(&var["name"]),
                value: opt(&var["value"]),
                raw: var.get("raw").map(bytes),
            })
            .collect();
    }
    options
}
fn execute(case: &Value) -> Result<Value, WireError> {
    let args = restore(&case["args"]);
    if case["operation"] == "answerEnvSend" {
        let mut request = vec![39, 1];
        request.extend(bytes(&args["request"]));
        let table = args["table"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| EnvVar {
                name: utf16(&v["name"]),
                value: bytes(&v["value"]),
            })
            .collect::<Vec<_>>();
        let user = if args["user"].get("$undefined").is_some() {
            None
        } else {
            Some(bytes(&args["user"]))
        };
        let answer = answer_env_send(
            &plan(request),
            &table,
            user.as_deref(),
            &WireLimits::default(),
        )?;
        Ok(json!({"bytes":answer.bytes.as_slice(),"evaluated":answer.evaluated}))
    } else {
        let mut prepared = PreparedOptions::new(options(&args["options"]), WireLimits::default())?;
        let operations = args["operations"].as_array().unwrap();
        assert_eq!(operations.len(), 1);
        assert_eq!(operations[0]["op"], "feed");
        let response =
            prepared.answer_environment(&plan(unframe(&bytes(&operations[0]["bytes"]))), None)?;
        let wire = frame(response.as_slice());
        Ok(
            json!({"events":[{"step":0,"kind":"send","bytes":wire}],"results":[{"step":0,"outcome":observe(Ok(json!({"deviceName":prepared.device_name().map_or_else(undefined,string),"canRetry":prepared.can_retry_device_name()?})))}],"pending":0,"unhandled":[]}),
        )
    }
}
#[test]
fn complete_environment_observations_match_pure_api_with_exact_inventory() {
    let mut inventory = BTreeMap::new();
    let mut excluded = 0;
    for case in cases("environment") {
        if case["scope"] != "original_replay" {
            assert_eq!(case["scope"], "intentional_correction");
            excluded += 1;
            continue;
        }
        *inventory
            .entry(case["operation"].as_str().unwrap())
            .or_insert(0) += 1;
        if case["id"] == "environment-wire:74" {
            let actual = execute(case).unwrap();
            assert!(!support::same_value(
                &observe(Ok(actual.clone())),
                &case["outcome"]
            ));
            let overrides: Value = serde_json::from_str(include_str!(
                "../../../contracts/tn5250-wire/scope-overrides.json"
            ))
            .unwrap();
            let targets = overrides["overrides"].as_array().unwrap();
            assert_eq!(targets.len(), 1);
            assert_eq!(targets[0]["id"], case["id"]);
            let native = bytes(&targets[0]["native_expected_send_bytes"]);
            let expected = json!({"events":[{"step":0,"kind":"send","bytes":native}],"results":[{"step":0,"outcome":observe(Ok(json!({"deviceName":undefined(),"canRetry":false})))}],"pending":0,"unhandled":[]});
            assert!(support::same_value(&actual, &expected));
        } else {
            assert_outcome(
                execute(case),
                &case["outcome"],
                case["id"].as_str().unwrap(),
            );
        }
    }
    assert_eq!(
        inventory,
        BTreeMap::from([("answerEnvSend", 40), ("telnet_sequence", 39)])
    );
    assert_eq!(excluded, 6);
}
#[test]
fn independent_prefix_seed_printer_and_unicode_targets_keep_information() {
    let corrections: Value = serde_json::from_str(include_str!(
        "../../../contracts/tn5250-wire/corrections.json"
    ))
    .unwrap();
    let family = corrections["families"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == "environment_information_preservation")
        .unwrap();
    let cases = family["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 4);
    for case in cases {
        let mut input = TelnetOptions::new(u("IBM-3179-2"));
        input.kbd_type = Some(u("USB"));
        input.code_page = Some(37);
        input.char_set = Some(697);
        let mut prepared = PreparedOptions::new(input, WireLimits::default()).unwrap();
        let response = prepared
            .answer_environment(&plan(bytes(&case["input"]["environment_request"])), None)
            .unwrap();
        assert_eq!(
            frame(response.as_slice()),
            bytes(&case["expected"]["send_bytes"]),
            "{}",
            case["id"]
        );
    }
    let family = corrections["families"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == "printer_declarations")
        .unwrap();
    let cases = family["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 4);
    for case in cases {
        let i = &case["input"];
        let transform = if i["transform_to"].is_null() {
            None
        } else {
            Some(
                i["transform_to"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
                    .collect::<Vec<_>>(),
            )
        };
        let d = ts5250_tn5250::terminal_type::printer_declaration(
            u32::try_from(size(&i["ccsid"])).unwrap(),
            transform.as_deref(),
            &WireLimits::default(),
        )
        .unwrap();
        let mut options = TelnetOptions::new(u(d.terminal_type));
        options.user_vars = d.user_vars;
        options.send_conf_rec = false;
        let mut prepared = PreparedOptions::new(options, WireLimits::default()).unwrap();
        let response = prepared
            .answer_environment(&plan(bytes(&i["environment_request"])), None)
            .unwrap();
        assert_eq!(
            frame(response.as_slice()),
            bytes(&case["expected"]["send_bytes"])
        );
    }
    let family = corrections["families"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == "unicode_wire")
        .unwrap();
    let cases = family["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 9);
    let mut env_cases = 0;
    for case in cases {
        let i = &case["input"];
        if i["field"] == "terminal" {
            continue;
        }
        let value = i["value"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
            .collect::<Vec<_>>();
        let mut options = TelnetOptions::new(u("IBM-3179-2"));
        options.send_conf_rec = false;
        if i["field"] == "device" {
            options.device_name = Some(value);
        } else {
            options.associated_printer = Some(value);
        }
        let mut prepared = PreparedOptions::new(options, WireLimits::default()).unwrap();
        let response = prepared
            .answer_environment(&plan(unframe(&bytes(&i["request_bytes"]))), None)
            .unwrap();
        assert_eq!(
            frame(response.as_slice()),
            bytes(&case["expected"]["send_bytes"])
        );
        env_cases += 1;
    }
    assert_eq!(env_cases, 6);
}
#[test]
fn plan_defers_values_preserves_seed_bytes_and_matches_full_utf16_names() {
    let limits = WireLimits::default();
    let seed = [0, 1, 2, 3, 255, 5, 6, 7];
    let mut request = vec![39, 1, 3];
    request.extend(b"IBMRSEED");
    request.extend(seed);
    request.extend([3]);
    assert_eq!(server_seed_of(&request), Some(seed));
    assert_eq!(plan(request).server_seed(), Some(seed));
    for n in 0..8 {
        let mut r = vec![39, 1, 3];
        r.extend(b"IBMRSEED");
        r.extend(&seed[..n]);
        assert_eq!(server_seed_of(&r), None);
    }
    let mut input = TelnetOptions::new(u("T"));
    input.device_name = Some(u("D="));
    input.send_conf_rec = false;
    let mut prepared = PreparedOptions::new(input, limits).unwrap();
    let request = plan([&[39, 1, 3][..], b"DEVNAME", &[3], b"DEVNAME"].concat());
    assert_eq!(prepared.device_name(), None);
    let reply = prepared.answer_environment(&request, None).unwrap();
    assert_eq!(
        reply.as_slice(),
        [
            &[39, 0, 3][..],
            b"DEVNAME",
            &[1],
            b"D0",
            &[3],
            b"DEVNAME",
            &[1],
            b"D1"
        ]
        .concat()
    );
    assert_eq!(prepared.device_name(), Some(&u("D1")[..]));
    let table = [
        EnvVar {
            name: vec![0x0158],
            value: vec![65],
        },
        EnvVar {
            name: vec![88],
            value: vec![66],
        },
        EnvVar {
            name: vec![88],
            value: vec![67],
        },
    ];
    let reply = answer_env_send(&plan(vec![39, 1, 3, 88]), &table, None, &limits).unwrap();
    assert_eq!(reply.bytes.as_slice(), [3, 88, 1, 66]);
    assert_eq!(reply.evaluated, [1]);
    let mut original = vec![39, 1, 3, 88];
    let snapshot = plan(original.clone());
    original[3] = 89;
    assert_eq!(
        answer_env_send(&snapshot, &table, None, &limits)
            .unwrap()
            .bytes
            .as_slice(),
        [3, 88, 1, 66]
    );
}
#[test]
fn explicit_auth_modes_do_not_retain_or_fallback_to_substitute_passwords() {
    let limits = WireLimits::default();
    let mut request = vec![39, 1, 0, 3];
    request.extend(b"IBMSUBSPW");
    request.push(3);
    request.extend(b"IBMRSEED");
    let request = plan(request);
    let seed = [0, 1, 2, 3, 255, 5, 6, 7];
    let ready = AuthOutcome::Ready {
        client_seed: seed,
        substitute: vec![0, 255, 3],
    };
    let failed = AuthOutcome::Failed { client_seed: seed };
    let mut input = TelnetOptions::new(u("T"));
    input.send_conf_rec = false;
    input.auth = AuthMode::Substitute {
        user: u(" a b "),
        password: u("SYNTHETIC_PASSWORD"),
    };
    let mut prepared = PreparedOptions::new(input, limits).unwrap();
    assert_eq!(prepared.auth_kind(), PreparedAuthKind::Substitute);
    assert!(matches!(
        prepared.answer_environment(&request, None),
        Err(WireError::InvalidConfig { .. })
    ));
    let response = prepared.answer_environment(&request, Some(&ready)).unwrap();
    let mut expected = vec![39, 0, 0];
    expected.extend(b"USER");
    expected.extend([1, 65, 32, 66, 3]);
    expected.extend(b"IBMSUBSPW");
    expected.extend([1, 2, 0, 255, 2, 3, 3]);
    expected.extend(b"IBMRSEED");
    expected.push(1);
    for b in seed {
        if b < 4 {
            expected.push(2);
        }
        expected.push(b);
    }
    assert_eq!(response.as_slice(), expected);
    let failure = prepared
        .answer_environment(&request, Some(&failed))
        .unwrap();
    let sub = b"IBMSUBSPW";
    let at = failure
        .as_slice()
        .windows(sub.len())
        .position(|w| w == sub)
        .unwrap()
        + sub.len();
    assert_eq!(&failure.as_slice()[at..at + 2], &[1, 3]);
    assert!(!format!("{prepared:?}").contains("SYNTHETIC_PASSWORD"));
    assert!(!format!("{ready:?}").contains("255"));
    assert!(!format!("{failed:?}").contains("255"));
    for (user, password, kind) in [
        (vec![0x00df; 5], u("p"), PreparedAuthKind::Substitute),
        (vec![0x00df; 6], u("p"), PreparedAuthKind::None),
        (u("u"), vec![1], PreparedAuthKind::Substitute),
        (u("u"), vec![32], PreparedAuthKind::None),
        (u("u"), vec![65; 129], PreparedAuthKind::None),
    ] {
        let mut input = TelnetOptions::new(u("T"));
        input.auth = AuthMode::Substitute { user, password };
        assert_eq!(
            PreparedOptions::new(input, limits).unwrap().auth_kind(),
            kind
        );
    }
    let mut input = TelnetOptions::new(u("T"));
    input.send_conf_rec = false;
    input.auth = AuthMode::LegacyCleartext {
        user: u("u"),
        password: vec![65, 0xd83d, 0xde00, 0x100, 32],
    };
    let mut legacy = PreparedOptions::new(input, limits).unwrap();
    let response = legacy.answer_environment(&request, None).unwrap();
    let at = response
        .as_slice()
        .windows(sub.len())
        .position(|w| w == sub)
        .unwrap()
        + sub.len();
    assert_eq!(&response.as_slice()[at..at + 6], &[1, 65, 0x3d, 2, 0, 3]);
}
#[test]
fn input_and_retained_totals_include_raw_shadowed_values_and_normalized_auth() {
    let limits = WireLimits::default();
    let make = || {
        let mut o = TelnetOptions::new(u("T"));
        o.user_vars = vec![
            UserVar {
                name: u("X"),
                value: Some(u("ignored")),
                raw: Some(vec![1]),
            },
            UserVar {
                name: u("Y"),
                value: None,
                raw: Some(vec![2]),
            },
        ];
        o
    };
    for (resource, small) in [
        (
            Resource::ConfigRawBytes,
            WireLimits {
                max_config_raw_bytes: 1,
                ..limits
            },
        ),
        (
            Resource::ConfigTextUnits,
            WireLimits {
                max_config_text_units: 9,
                ..limits
            },
        ),
        (
            Resource::UserVariables,
            WireLimits {
                max_user_variables: 1,
                ..limits
            },
        ),
    ] {
        assert!(
            matches!(PreparedOptions::new(make(),small),Err(WireError::LimitExceeded{resource:r,..}) if r==resource)
        );
    }
    let exact = WireLimits {
        max_config_raw_bytes: 2,
        max_config_text_units: 10,
        max_user_variables: 2,
        ..limits
    };
    assert_eq!(
        PreparedOptions::new(make(), exact)
            .unwrap()
            .retained_text_units(),
        10
    );
    let mut sub = TelnetOptions::new(u("T"));
    sub.auth = AuthMode::Substitute {
        user: u("u"),
        password: vec![65; 100],
    };
    assert_eq!(
        PreparedOptions::new(sub, limits)
            .unwrap()
            .retained_text_units(),
        2
    );
    let mut legacy = TelnetOptions::new(u("T"));
    legacy.auth = AuthMode::LegacyCleartext {
        user: u("u"),
        password: vec![65; 100],
    };
    assert_eq!(
        PreparedOptions::new(legacy, limits)
            .unwrap()
            .retained_text_units(),
        102
    );
    let mut expanded = TelnetOptions::new(u("T"));
    expanded.auth = AuthMode::Substitute {
        user: vec![0xdf; 5],
        password: u("p"),
    };
    assert!(matches!(
        PreparedOptions::new(
            expanded,
            WireLimits {
                max_config_text_units: 10,
                ..limits
            }
        ),
        Err(WireError::LimitExceeded {
            resource: Resource::ConfigTextUnits,
            limit: 10
        })
    ));
    let mut bad = TelnetOptions::new(vec![]);
    bad.auth = AuthMode::Substitute {
        user: vec![0xdf; 6],
        password: u("p"),
    };
    assert_eq!(
        PreparedOptions::new(
            bad,
            WireLimits {
                max_config_text_units: 7,
                ..limits
            }
        )
        .unwrap()
        .auth_kind(),
        PreparedAuthKind::None
    );
}
#[test]
fn failed_responses_restore_device_progress_and_include_framing_escape_budget() {
    let full = WireLimits::default();
    let mut input = TelnetOptions::new(u("T"));
    input.device_name = Some(u("D="));
    input.send_conf_rec = false;
    let request = plan([&[39, 1, 3][..], b"DEVNAME", &[3], b"DEVNAME"].concat());
    let small = WireLimits {
        max_outgoing_bytes: 18,
        ..full
    };
    let mut prepared = PreparedOptions::new(input, small).unwrap();
    for _ in 0..2 {
        assert!(matches!(
            prepared.answer_environment(&request, None),
            Err(WireError::LimitExceeded {
                resource: Resource::OutgoingBytes,
                ..
            })
        ));
        assert_eq!(prepared.device_name(), None);
    }
    let single = plan([&[39, 1, 3][..], b"DEVNAME"].concat());
    assert_eq!(
        prepared
            .answer_environment(&single, None)
            .unwrap()
            .as_slice(),
        [&[39, 0, 3][..], b"DEVNAME", &[1], b"D0"].concat()
    );
    assert!(prepared.answer_environment(&request, None).is_err());
    assert_eq!(prepared.device_name(), Some(&u("D0")[..]));
    let mut value = TelnetOptions::new(vec![]);
    value.send_conf_rec = false;
    value.user_vars = vec![UserVar {
        name: u("X"),
        value: None,
        raw: Some(vec![255]),
    }];
    let req = plan(vec![39, 1, 3, 88]);
    let exact = WireLimits {
        max_outgoing_bytes: 11,
        ..full
    };
    let mut exact_prepared = PreparedOptions::new(value, exact).unwrap();
    let response = exact_prepared.answer_environment(&req, None).unwrap();
    assert_eq!(frame(response.as_slice()).len(), 11);
    let mut value = TelnetOptions::new(vec![]);
    value.send_conf_rec = false;
    value.user_vars = vec![UserVar {
        name: u("X"),
        value: None,
        raw: Some(vec![255]),
    }];
    let mut too_small = PreparedOptions::new(
        value,
        WireLimits {
            max_outgoing_bytes: 10,
            ..full
        },
    )
    .unwrap();
    assert!(too_small.answer_environment(&req, None).is_err());
    let mut input = TelnetOptions::new(u("T"));
    input.device_name = Some(u("A"));
    input.send_conf_rec = false;
    let mut headroom = PreparedOptions::new(
        input,
        WireLimits {
            max_config_text_units: 3,
            ..full
        },
    )
    .unwrap();
    assert_eq!(headroom.retained_text_units(), 3);
    assert!(headroom.answer_environment(&single, None).is_err());
    assert_eq!(headroom.device_name(), None);
}
#[test]
fn zero_and_short_plan_limits_and_debug_do_not_expose_values() {
    let full = WireLimits::default();
    assert!(matches!(
        EnvPlan::new(
            vec![39, 1],
            &WireLimits {
                max_subnegotiation_bytes: 1,
                ..full
            }
        ),
        Err(WireError::LimitExceeded {
            resource: Resource::SubnegotiationBytes,
            ..
        })
    ));
    for input in [vec![], vec![39], vec![24, 1], vec![39, 0]] {
        assert!(matches!(
            EnvPlan::new(input, &full),
            Err(WireError::InvalidConfig { .. })
        ));
    }
    let secret = u("SYNTHETIC_SECRET");
    let mut options = TelnetOptions::new(secret.clone());
    options.auth = AuthMode::Substitute {
        user: u("u"),
        password: secret.clone(),
    };
    for text in [format!("{:?}", options.auth), format!("{options:?}")] {
        assert!(!text.contains("SYNTHETIC_SECRET"));
        assert!(!text.contains(&format!("{secret:?}")));
    }
    let prepared = PreparedOptions::new(options, full).unwrap();
    assert!(!format!("{prepared:?}").contains("SYNTHETIC_SECRET"));
    let table = [EnvVar {
        name: secret.clone(),
        value: b"SYNTHETIC_SECRET".to_vec(),
    }];
    assert!(!format!("{:?}", table[0]).contains(&format!("{secret:?}")));
    let payload = plan([&[39, 1, 3][..], b"SYNTHETIC_SECRET"].concat());
    assert!(!format!("{payload:?}").contains("SYNTHETIC_SECRET"));
    assert!(
        answer_env_send(
            &plan(vec![39, 1, 3]),
            &[],
            None,
            &WireLimits {
                max_outgoing_bytes: 0,
                ..full
            }
        )
        .unwrap()
        .bytes
        .as_slice()
        .is_empty()
    );
    let mut prepared = PreparedOptions::new(
        TelnetOptions::new(vec![]),
        WireLimits {
            max_outgoing_bytes: 0,
            ..full
        },
    )
    .unwrap();
    assert!(
        prepared
            .answer_environment(&plan(vec![39, 1]), None)
            .is_err()
    );
}
#[test]
fn authentication_wait_does_not_prefetch_device_and_empty_substitute_has_value() {
    let mut input = TelnetOptions::new(u("T"));
    input.device_name = Some(u("D="));
    input.send_conf_rec = false;
    input.auth = AuthMode::Substitute {
        user: u("u"),
        password: u("p"),
    };
    let mut prepared = PreparedOptions::new(input, WireLimits::default()).unwrap();
    let request = plan([&[39, 1, 3][..], b"DEVNAME", &[3], b"IBMSUBSPW"].concat());
    assert!(prepared.answer_environment(&request, None).is_err());
    assert_eq!(prepared.device_name(), None);
    let outcome = AuthOutcome::Ready {
        client_seed: [0; 8],
        substitute: vec![],
    };
    let result = prepared
        .answer_environment(&request, Some(&outcome))
        .unwrap();
    assert_eq!(
        result.as_slice(),
        [
            &[39, 0, 3][..],
            b"DEVNAME",
            &[1],
            b"D0",
            &[3],
            b"IBMSUBSPW",
            &[1]
        ]
        .concat()
    );
    assert_eq!(prepared.device_name(), Some(&u("D0")[..]));
}
#[test]
fn independent_user_targets_apply_to_legacy_and_both_substitute_outcomes() {
    let evidence: Value = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261114-native-tn5250-wire/acs-user-observations.json"
    ))
    .unwrap();
    let cases = evidence["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 15);
    let ready = AuthOutcome::Ready {
        client_seed: [1; 8],
        substitute: vec![0, 255],
    };
    let failed = AuthOutcome::Failed {
        client_seed: [2; 8],
    };
    let request = plan([&[39, 1, 0][..], b"USER"].concat());
    for case in cases {
        let raw = case["acs_observed"]["user"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
            .collect::<Vec<_>>();
        for mode in 0..3 {
            let mut input = TelnetOptions::new(u("T"));
            input.send_conf_rec = false;
            input.auth = if mode == 0 {
                AuthMode::LegacyCleartext {
                    user: raw.clone(),
                    password: u("Test123"),
                }
            } else {
                AuthMode::Substitute {
                    user: raw.clone(),
                    password: u("Test123"),
                }
            };
            let mut prepared = PreparedOptions::new(input, WireLimits::default()).unwrap();
            assert_eq!(
                prepared.auth_kind() != PreparedAuthKind::None,
                case["native_expected"]["eligible"].as_bool().unwrap(),
                "{}",
                case["id"]
            );
            let response = prepared
                .answer_environment(
                    &request,
                    match mode {
                        0 => None,
                        1 => Some(&ready),
                        _ => Some(&failed),
                    },
                )
                .unwrap();
            assert_eq!(
                response.as_slice(),
                bytes(&case["native_expected"]["payload"]),
                "{} mode={mode}",
                case["id"]
            );
            assert_eq!(
                frame(response.as_slice()),
                bytes(&case["native_expected"]["framed"])
            );
        }
    }
}
#[test]
fn override_manifest_pins_the_immutable_source_and_rejected_old_user_frame() {
    use sha2::{Digest, Sha256};
    let manifest: Value = serde_json::from_str(include_str!(
        "../../../contracts/tn5250-wire/scope-overrides.json"
    ))
    .unwrap();
    assert_eq!(manifest["schema_version"], 1);
    assert_eq!(
        manifest["source_fixture"]["sha256"],
        format!(
            "{:x}",
            Sha256::digest(include_bytes!(
                "../../../contracts/tn5250-wire/fixtures.json"
            ))
        )
    );
    let list = manifest["overrides"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    let entry = &list[0];
    assert_eq!(entry["family"], "environment");
    assert_eq!(entry["original_scope"], "original_replay");
    assert_eq!(entry["effective_scope"], "intentional_correction");
    assert_eq!(entry["correction_group"], "auth-user-wire");
    assert_eq!(
        entry["source"]["sha256"],
        format!(
            "{:x}",
            Sha256::digest(include_bytes!(
                "../../../.aidev/works/20261114-native-tn5250-wire/acs-user-observations.json"
            ))
        )
    );
    let evidence: Value = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261114-native-tn5250-wire/acs-user-observations.json"
    ))
    .unwrap();
    assert_eq!(
        evidence["cases"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["id"] == entry["source"]["case_id"])
            .count(),
        1
    );
    let source = cases("environment")
        .iter()
        .find(|c| c["id"] == entry["id"])
        .unwrap();
    assert_eq!(source["scope"], entry["original_scope"]);
    let original = restore(&source["outcome"]["ok"]);
    assert_eq!(
        bytes(&original["events"][0]["bytes"]),
        bytes(&entry["saved_original_send_bytes"])
    );
    assert_ne!(
        entry["saved_original_send_bytes"],
        entry["native_expected_send_bytes"]
    );
}
#[test]
fn all_substitute_bytes_escape_only_env_controls_and_then_telnet_iac() {
    let mut input = TelnetOptions::new(u("T"));
    input.send_conf_rec = false;
    input.auth = AuthMode::Substitute {
        user: u("u"),
        password: u("p"),
    };
    let mut prepared = PreparedOptions::new(input, WireLimits::default()).unwrap();
    let values = (0..=255).collect::<Vec<u8>>();
    let outcome = AuthOutcome::Ready {
        client_seed: [0; 8],
        substitute: values.clone(),
    };
    let request = plan([&[39, 1, 3][..], b"IBMSUBSPW"].concat());
    let actual = prepared
        .answer_environment(&request, Some(&outcome))
        .unwrap();
    let mut expected = vec![39, 0, 3];
    expected.extend(b"IBMSUBSPW");
    expected.push(1);
    for b in values {
        if b < 4 {
            expected.push(2);
        }
        expected.push(b);
    }
    assert_eq!(actual.as_slice(), expected);
    let escaped = frame(actual.as_slice());
    assert_eq!(escaped.iter().filter(|b| **b == 255).count(), 4);
}
#[test]
fn originally_classified_unicode_associated_scenarios_replay_without_omission() {
    let ids = [
        "environment-wire:76",
        "environment-wire:77",
        "environment-wire:78",
    ];
    let mut checked = vec![];
    for case in cases("environment") {
        if !ids.contains(&case["id"].as_str().unwrap()) {
            continue;
        }
        assert_eq!(case["scope"], "intentional_correction");
        assert_outcome(
            execute(case),
            &case["outcome"],
            case["id"].as_str().unwrap(),
        );
        checked.push(case["id"].as_str().unwrap());
    }
    assert_eq!(checked, ids);
}
#[test]
fn all_saved_unicode_environment_scenarios_have_explicit_full_frame_targets() {
    use sha2::{Digest, Sha256};
    let targets: Value = serde_json::from_str(include_str!(
        "../../../contracts/tn5250-wire/environment-targets.json"
    ))
    .unwrap();
    assert_eq!(targets["schema_version"], 1);
    assert_eq!(
        targets["source_fixture"]["sha256"],
        format!(
            "{:x}",
            Sha256::digest(include_bytes!(
                "../../../contracts/tn5250-wire/fixtures.json"
            ))
        )
    );
    let targets = targets["cases"].as_array().unwrap();
    assert_eq!(targets.len(), 6);
    let mut preserved = 0;
    let mut corrected = 0;
    for target in targets {
        let source = cases("environment")
            .iter()
            .find(|c| c["id"] == target["id"])
            .unwrap();
        assert_eq!(source["scope"], "intentional_correction");
        assert_eq!(source["correction_group"], "utf16-wire");
        let original = restore(&source["outcome"]["ok"]);
        assert_eq!(
            bytes(&original["events"][0]["bytes"]),
            bytes(&target["saved_original_send_bytes"])
        );
        let actual = execute(source).unwrap();
        assert_eq!(
            bytes(&actual["events"][0]["bytes"]),
            bytes(&target["native_expected_send_bytes"])
        );
        if target["actual_change_from_original"] == true {
            corrected += 1;
            assert!(!support::same_value(&actual, &original));
            let expected = json!({"events":[{"step":0,"kind":"send","bytes":target["native_expected_send_bytes"]}],"results":[{"step":0,"outcome":observe(Ok(json!({"deviceName":"D😀","canRetry":false})))}],"pending":0,"unhandled":[]});
            assert!(support::same_value(&actual, &expected));
        } else {
            preserved += 1;
            assert!(support::same_value(&actual, &original));
        }
    }
    assert_eq!((preserved, corrected), (3, 3));
}
#[test]
fn unused_device_environment_is_charged_as_input_but_not_semantically_evaluated() {
    let limits = WireLimits::default();
    let mut unused = TelnetOptions::new(u("T"));
    unused.device_env.start_index = 10;
    unused.device_env.collision_random = Some(1.0);
    let prepared = PreparedOptions::new(unused, limits).unwrap();
    assert_eq!(prepared.retained_text_units(), 1);
    let mut active = TelnetOptions::new(u("T"));
    active.device_name = Some(u("A"));
    active.device_env.start_index = 10;
    active.device_env.collision_random = Some(1.0);
    assert!(matches!(
        PreparedOptions::new(active, limits),
        Err(WireError::InvalidConfig { .. })
    ));
    let mut unused = TelnetOptions::new(u("T"));
    unused.device_env.computer = Some(u("XX"));
    assert!(matches!(
        PreparedOptions::new(
            unused,
            WireLimits {
                max_config_text_units: 2,
                ..limits
            }
        ),
        Err(WireError::LimitExceeded {
            resource: Resource::ConfigTextUnits,
            limit: 2
        })
    ));
}
#[test]
fn legacy_password_alias_targets_escape_after_low8_while_preserving_head_only_extension() {
    let evidence: Value = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261114-native-tn5250-wire/legacy-password-alias-observations.json"
    ))
    .unwrap();
    let cases = evidence["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 5);
    let request = plan([&[39, 1, 3][..], b"IBMSUBSPW"].concat());
    let mut changed = 0;
    let mut preserved = 0;
    for case in cases {
        let password = case["password_units"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
            .collect();
        let mut input = TelnetOptions::new(u("T"));
        input.send_conf_rec = false;
        input.auth = AuthMode::LegacyCleartext {
            user: u("u"),
            password,
        };
        let mut prepared = PreparedOptions::new(input, WireLimits::default()).unwrap();
        assert_eq!(prepared.auth_kind(), PreparedAuthKind::LegacyCleartext);
        let result = prepared.answer_environment(&request, None).unwrap();
        assert_eq!(result.as_slice(), bytes(&case["native_payload"]));
        let actual = frame(result.as_slice());
        assert_eq!(actual, bytes(&case["native_frame"]));
        if case["changes_original"] == true {
            changed += 1;
            assert_ne!(actual, bytes(&case["original_frame"]));
        } else {
            preserved += 1;
            assert_eq!(actual, bytes(&case["original_frame"]));
        }
    }
    assert_eq!((changed, preserved), (3, 2));
}
#[test]
fn failed_substitute_keeps_the_value_marker_and_no_substitute_bytes() {
    let mut input = TelnetOptions::new(u("T"));
    input.send_conf_rec = false;
    input.auth = AuthMode::Substitute {
        user: u("u"),
        password: u("SYNTHETIC_PASSWORD"),
    };
    let mut prepared = PreparedOptions::new(input, WireLimits::default()).unwrap();
    let request = plan([&[39, 1, 3][..], b"IBMSUBSPW"].concat());
    let failed = AuthOutcome::Failed {
        client_seed: [0, 1, 2, 3, 255, 5, 6, 7],
    };
    let actual = prepared
        .answer_environment(&request, Some(&failed))
        .unwrap();
    // 実ACSの二つの失敗経路に共通する、known empty SUBSPWの完全payload。
    let expected = [&[39, 0, 3][..], b"IBMSUBSPW", &[1]].concat();
    assert_eq!(actual.as_slice(), expected);
    assert_eq!(
        frame(actual.as_slice()),
        [&[255, 250][..], &expected, &[255, 240]].concat()
    );
    let evidence: Value = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261114-native-tn5250-wire/acs-auth-failure-observations.json"
    ))
    .unwrap();
    let cases = evidence["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 2);
    assert_eq!(
        cases
            .iter()
            .map(|case| case["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["serverSeed", "clientSeed"]
    );
    // 失敗原因の処理はcallerに属する。両経路の確定結果を同じ明示Failedへ写す。
    for case in cases {
        let actual = prepared
            .answer_environment(&request, Some(&failed))
            .unwrap();
        assert_eq!(actual.as_slice(), bytes(&case["native_payload"]));
        assert_eq!(frame(actual.as_slice()), bytes(&case["native_frame"]));
        assert_eq!(bytes(&case["acs_response"]), bytes(&case["native_frame"]));
        assert_eq!(actual.as_slice().len(), 13);
        assert_eq!(actual.as_slice().last(), Some(&1));
    }
}
