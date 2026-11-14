mod support;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use support::{assert_outcome, cases, restore, size, undefined};
use ts5250_tn5250::telnet::device_name::{
    DeviceNameEnv, DeviceNameGenerator, has_device_name_symbols, next_device_name,
    upper_device_name,
};
use ts5250_tn5250::terminal_type::{
    PrinterDeclaration, ScreenSize, is_dbcs_ccsid, printer_declaration, printer_terminal_type_for,
    terminal_type_for,
};
use ts5250_tn5250::{Resource, UserVar, WireError, WireLimits};
fn utf16(value: &Value) -> Vec<u16> {
    if let Some(s) = value.as_str() {
        s.encode_utf16().collect()
    } else {
        value["$utf16"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
            .collect()
    }
}
fn string(value: &[u16]) -> Value {
    String::from_utf16(value).map_or_else(|_| json!({"$utf16":value}), |s| json!(s))
}
fn optional(value: &Value) -> Option<Vec<u16>> {
    (!value.is_null() && value.get("$undefined").is_none()).then(|| utf16(value))
}
fn current(generator: &DeviceNameGenerator) -> Value {
    generator.current().map_or_else(undefined, string)
}
fn env(value: &Value) -> DeviceNameEnv {
    DeviceNameEnv {
        printer: value["printer"].as_bool().unwrap_or(false),
        session: optional(&value["sessionName"]),
        computer: optional(&value["computerName"]),
        user: optional(&value["userName"]),
        start_index: value
            .get("startIndex")
            .map_or(0, |v| u8::try_from(size(v)).unwrap()),
        collision_random: None,
    }
}
fn generator(
    pattern: Vec<u16>,
    mut environment: DeviceNameEnv,
    random: Option<f64>,
    retry: bool,
) -> Result<DeviceNameGenerator, WireError> {
    environment.collision_random = random;
    DeviceNameGenerator::new(pattern, environment, retry, WireLimits::default())
}
/// Rustは値を受けるのでcallbackを呼ばない。JSのprovider観測数はsnapshot境界の投影として明示する。
fn entropy_calls(pattern: &[u16]) -> usize {
    usize::from(pattern.iter().filter(|u| **u == 61).count() >= 2)
}
fn execute_device(case: &Value) -> Result<Value, WireError> {
    let args = restore(&case["args"]);
    let limits = WireLimits::default();
    match case["operation"].as_str().unwrap() {
        "hasDeviceNameSymbols" => Ok(json!(has_device_name_symbols(&utf16(&args[0])))),
        "upperDeviceName" => upper_device_name(&utf16(&args[0]), &limits).map(|v| string(&v)),
        "nextDeviceName" => next_device_name(&utf16(&args[0]), &limits)
            .map(|v| v.as_deref().map_or_else(undefined, string)),
        "generator" => {
            let pattern = utf16(&args["pattern"]);
            let calls = entropy_calls(&pattern);
            let mut g = generator(
                pattern,
                env(&args["env"]),
                args["random"].as_f64(),
                args["retryPlain"].as_bool().unwrap(),
            )?;
            let mut steps = vec![];
            for _ in 0..size(&args["count"]) {
                let before = json!({"current":current(&g),"retry":g.can_retry()?});
                let next = g.next()?;
                steps.push(json!({"before":before,"next":string(&next),"current":current(&g),"retry":g.can_retry()?,"random_calls":calls}));
            }
            Ok(json!(steps))
        }
        "generator_sequence" => {
            let pattern = utf16(&args["pattern"]);
            let calls = entropy_calls(&pattern);
            let mut g = generator(
                pattern,
                DeviceNameEnv {
                    start_index: u8::try_from(size(&args["startIndex"])).unwrap(),
                    ..DeviceNameEnv::default()
                },
                args["random"].as_f64(),
                false,
            )?;
            let mut steps = vec![];
            for _ in 0..size(&args["count"]) {
                let value = g.next()?;
                steps.push(json!({"value":string(&value),"retry":g.can_retry()?}));
            }
            Ok(json!({"steps":steps,"random_calls":calls}))
        }
        "generator_session" => {
            let mut g = generator(
                vec![42],
                DeviceNameEnv {
                    session: optional(&args[0]),
                    ..DeviceNameEnv::default()
                },
                None,
                false,
            )?;
            Ok(json!([string(&g.next()?), string(&g.next()?)]))
        }
        "generator_missing" => {
            let mut g = generator(utf16(&args[0]), DeviceNameEnv::default(), None, false)?;
            let initial = current(&g);
            let retry_before = g.can_retry()?;
            let first = g.next()?;
            let retry_after = g.can_retry()?;
            let second = g.next()?;
            Ok(json!([
                initial,
                retry_before,
                string(&first),
                retry_after,
                string(&second)
            ]))
        }
        "device_digest" => {
            let pattern = utf16(&args["pattern"]);
            let calls = entropy_calls(&pattern);
            let mut g = generator(
                pattern,
                DeviceNameEnv {
                    start_index: u8::try_from(size(&args["startIndex"])).unwrap(),
                    ..DeviceNameEnv::default()
                },
                args["random"].as_f64(),
                false,
            )?;
            let count = size(&args["count"]);
            let mut digest = Sha256::new();
            let mut samples = vec![];
            let mut exhausted_at = None;
            let mut previous_retry = None;
            for index in 0..count {
                let value = g.next()?;
                let retry = g.can_retry()?;
                digest.update(u32::try_from(value.len()).unwrap().to_be_bytes());
                for unit in &value {
                    digest.update(unit.to_be_bytes());
                }
                digest.update([u8::from(retry)]);
                if !retry && exhausted_at.is_none() {
                    exhausted_at = Some(index);
                }
                if index < 3 || index >= count - 3 || previous_retry != Some(retry) {
                    samples.push(json!({"index":index,"value":string(&value),"retry":retry}));
                }
                previous_retry = Some(retry);
            }
            Ok(
                json!({"sha256":format!("{:x}",digest.finalize()),"samples":samples,"exhausted_at":exhausted_at,"random_calls":calls,"current":current(&g)}),
            )
        }
        _ => panic!("unknown typed device operation"),
    }
}
fn variable(value: &UserVar) -> Value {
    let mut result = serde_json::Map::new();
    result.insert("name".into(), string(&value.name));
    if let Some(v) = &value.value {
        result.insert("value".into(), string(v));
    }
    if let Some(v) = &value.raw {
        result.insert("raw".into(), json!(v));
    }
    Value::Object(result)
}
fn declaration(value: &PrinterDeclaration) -> Value {
    json!({"terminalType":value.terminal_type,"userVars":value.user_vars.iter().map(variable).collect::<Vec<_>>()})
}
fn execute_vocabulary(case: &Value) -> Result<Value, WireError> {
    let args = restore(&case["args"]);
    let ccsid = u32::try_from(size(&args[0])).unwrap();
    if case["operation"] == "terminalTypeFor" {
        let size = if args[1] == "27x132" {
            ScreenSize::Size27x132
        } else {
            ScreenSize::Size24x80
        };
        Ok(json!({"dbcs":is_dbcs_ccsid(ccsid),"type":terminal_type_for(ccsid,size)}))
    } else {
        let model = optional(&args[1]);
        let d = printer_declaration(ccsid, model.as_deref(), &WireLimits::default())?;
        Ok(
            json!({"declaration":declaration(&d),"terminal":printer_terminal_type_for(ccsid,model.is_some())}),
        )
    }
}
#[test]
fn every_typed_device_and_declaration_contract_keeps_its_operation_inventory() {
    let mut inventory = BTreeMap::new();
    let mut excluded = BTreeMap::new();
    for case in cases("device") {
        let op = case["operation"].as_str().unwrap();
        if case["scope"] != "original_replay" {
            *excluded.entry(case["scope"].as_str().unwrap()).or_insert(0) += 1;
            continue;
        }
        *inventory.entry(op).or_insert(0) += 1;
        assert_outcome(
            execute_device(case),
            &case["outcome"],
            case["id"].as_str().unwrap(),
        );
    }
    assert_eq!(
        inventory,
        BTreeMap::from([
            ("hasDeviceNameSymbols", 21),
            ("upperDeviceName", 21),
            ("nextDeviceName", 31),
            ("generator", 46),
            ("generator_sequence", 18),
            ("device_digest", 2),
            ("generator_session", 8),
            ("generator_missing", 4)
        ])
    );
    assert_eq!(
        excluded,
        BTreeMap::from([("intentional_correction", 2), ("js_observation", 14)])
    );
    let mut inventory = BTreeMap::new();
    for case in cases("vocabulary") {
        let op = case["operation"].as_str().unwrap();
        if !["terminalTypeFor", "printerDeclaration"].contains(&op) {
            continue;
        }
        assert_eq!(case["scope"], "original_replay");
        *inventory.entry(op).or_insert(0) += 1;
        assert_outcome(
            execute_vocabulary(case),
            &case["outcome"],
            case["id"].as_str().unwrap(),
        );
    }
    assert_eq!(
        inventory,
        BTreeMap::from([("terminalTypeFor", 24), ("printerDeclaration", 48)])
    );
}
fn plain_units(value: &Value) -> Vec<u16> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
        .collect()
}
#[test]
fn independent_acs_name_sequences_and_printer_wires_match_saved_facts() {
    let corrections: Value = serde_json::from_str(include_str!(
        "../../../contracts/tn5250-wire/corrections.json"
    ))
    .unwrap();
    let families = corrections["families"].as_array().unwrap();
    let names = families
        .iter()
        .find(|f| f["id"] == "device_sequences")
        .unwrap()["cases"]
        .as_array()
        .unwrap();
    assert_eq!(names.len(), 12);
    for case in names {
        let input = &case["input"];
        let e = &input["env"];
        assert_eq!(
            e["collision_random"].as_f64().unwrap().to_bits(),
            0x3fef_ffff_ffff_ffff
        );
        let env = DeviceNameEnv {
            printer: e["printer"].as_bool().unwrap(),
            session: Some(plain_units(&e["session"])),
            computer: Some(plain_units(&e["computer"])),
            user: Some(plain_units(&e["user"])),
            start_index: u8::try_from(size(&e["start_index"])).unwrap(),
            collision_random: e["collision_random"].as_f64(),
        };
        let mut g = DeviceNameGenerator::new(
            plain_units(&input["pattern"]),
            env,
            input["retry_plain"].as_bool().unwrap(),
            WireLimits::default(),
        )
        .unwrap_or_else(|error| {
            panic!(
                "{} {error:?} random={:?}",
                case["id"],
                e["collision_random"].as_f64()
            )
        });
        let expected = case["expected"]["names"].as_array().unwrap();
        assert_eq!(expected.len(), 40);
        for name in expected {
            assert_eq!(g.next().unwrap(), plain_units(name), "{}", case["id"]);
        }
    }
    let printers = families
        .iter()
        .find(|f| f["id"] == "printer_declarations")
        .unwrap()["cases"]
        .as_array()
        .unwrap();
    assert_eq!(printers.len(), 4);
    for case in printers {
        let input = &case["input"];
        let model = if input["transform_to"].is_null() {
            None
        } else {
            Some(plain_units(&input["transform_to"]))
        };
        let d = printer_declaration(
            u32::try_from(size(&input["ccsid"])).unwrap(),
            model.as_deref(),
            &WireLimits::default(),
        )
        .unwrap();
        assert_eq!(
            d.terminal_type.encode_utf16().collect::<Vec<_>>(),
            plain_units(&case["expected"]["terminal_type"])
        );
        // ここでは宣言の順序/省略/rawだけを比較する。ENV要求処理そのものはT6が所有する。
        let mut payload = vec![39, 0, 0, 3];
        payload.extend(b"DEVNAME");
        payload.push(1);
        for var in &d.user_vars {
            payload.push(3);
            payload.extend(var.name.iter().map(|u| *u as u8));
            payload.push(1);
            if let Some(raw) = &var.raw {
                payload.extend(raw);
            } else if let Some(value) = &var.value {
                payload.extend(value.iter().map(|u| *u as u8));
            }
        }
        let mut wire = vec![255, 250];
        for b in payload {
            wire.push(b);
            if b == 255 {
                wire.push(b);
            }
        }
        wire.extend([255, 240]);
        assert_eq!(
            wire,
            plain_units(&case["expected"]["send_bytes"])
                .into_iter()
                .map(|u| u as u8)
                .collect::<Vec<_>>(),
            "{}",
            case["id"]
        );
    }
}
#[test]
fn measured_newline_boundaries_do_not_increment_or_drop_the_suffix() {
    let observations: Value = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261114-native-tn5250-wire/device-helper-boundary-observations.json"
    ))
    .unwrap();
    let cases = observations["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 8);
    for case in cases {
        assert_eq!(
            next_device_name(&plain_units(&case["input_units"]), &WireLimits::default()).unwrap(),
            Some(plain_units(&case["next_units"]))
        );
    }
}
#[test]
fn configuration_limits_entropy_and_redaction_preserve_typed_boundaries() {
    let limits = WireLimits::default();
    for random in [
        None,
        Some(-0.1),
        Some(1.0),
        Some(f64::NAN),
        Some(f64::INFINITY),
    ] {
        assert!(matches!(
            DeviceNameGenerator::new(
                vec![61, 61],
                DeviceNameEnv {
                    collision_random: random,
                    ..DeviceNameEnv::default()
                },
                false,
                limits
            ),
            Err(WireError::InvalidConfig { .. })
        ));
    }
    assert!(matches!(
        DeviceNameGenerator::new(
            vec![61],
            DeviceNameEnv {
                start_index: 10,
                ..DeviceNameEnv::default()
            },
            false,
            limits
        ),
        Err(WireError::InvalidConfig { .. })
    ));
    let mut zero = limits;
    zero.max_config_text_units = 0;
    assert!(matches!(
        DeviceNameGenerator::new(vec![], DeviceNameEnv::default(), false, zero),
        Err(WireError::LimitExceeded {
            resource: Resource::ConfigTextUnits,
            limit: 0
        })
    ));
    let tiny = WireLimits {
        max_config_text_units: 2,
        ..limits
    };
    let mut empty =
        DeviceNameGenerator::new(vec![], DeviceNameEnv::default(), false, tiny).unwrap();
    assert!(empty.next().unwrap().is_empty());
    let total = WireLimits {
        max_config_text_units: 3,
        ..limits
    };
    let mut exact =
        DeviceNameGenerator::new(vec![65], DeviceNameEnv::default(), false, total).unwrap();
    assert_eq!(exact.next().unwrap(), [65]);
    let mut over =
        DeviceNameGenerator::new(vec![65, 66], DeviceNameEnv::default(), false, total).unwrap();
    for _ in 0..2 {
        assert!(matches!(
            over.next(),
            Err(WireError::LimitExceeded {
                resource: Resource::ConfigTextUnits,
                limit: 3
            })
        ));
        assert_eq!(over.current(), None);
        assert!(!over.can_retry().unwrap());
    }
    assert!(matches!(
        DeviceNameGenerator::new(
            "ABCDEFGHIJK&USERN".encode_utf16().collect(),
            DeviceNameEnv {
                user: Some(vec![65]),
                ..DeviceNameEnv::default()
            },
            false,
            limits,
        ),
        Err(WireError::InvalidConfig { .. })
    ));
    let mut retry =
        DeviceNameGenerator::new(vec![65], DeviceNameEnv::default(), true, total).unwrap();
    assert_eq!(retry.next().unwrap(), [65]);
    assert!(matches!(
        retry.can_retry(),
        Err(WireError::LimitExceeded {
            resource: Resource::ConfigTextUnits,
            limit: 3
        })
    ));
    assert!(matches!(
        retry.next(),
        Err(WireError::LimitExceeded {
            resource: Resource::ConfigTextUnits,
            limit: 3
        })
    ));
    assert_eq!(retry.current(), Some(&[65][..]));
    assert!(matches!(
        DeviceNameGenerator::new(
            "ABCDEFGHIJK+&COMPN".encode_utf16().collect(),
            DeviceNameEnv {
                computer: Some(vec![65]),
                ..DeviceNameEnv::default()
            },
            false,
            limits,
        ),
        Err(WireError::InvalidConfig { .. })
    ));
    let mut missing = DeviceNameGenerator::new(
        "&USERN".encode_utf16().collect(),
        DeviceNameEnv::default(),
        false,
        limits,
    )
    .unwrap();
    assert_eq!(
        missing.next().unwrap(),
        "&USERN".encode_utf16().collect::<Vec<_>>()
    );
    assert!(!missing.can_retry().unwrap());
    let mut empty_value = DeviceNameGenerator::new(
        "&USERN".encode_utf16().collect(),
        DeviceNameEnv {
            user: Some(vec![]),
            ..DeviceNameEnv::default()
        },
        false,
        limits,
    )
    .unwrap();
    assert!(empty_value.next().unwrap().is_empty());
    let mut long_s = DeviceNameGenerator::new(
        "&UſERN".encode_utf16().collect(),
        DeviceNameEnv {
            user: Some(vec![65]),
            ..DeviceNameEnv::default()
        },
        false,
        limits,
    )
    .unwrap();
    assert_eq!(long_s.next().unwrap(), [65]);
    let unknown = WireLimits {
        max_config_text_units: 8,
        ..limits
    };
    let mut g = DeviceNameGenerator::new(
        "&ßßßßß".encode_utf16().collect(),
        DeviceNameEnv::default(),
        false,
        unknown,
    )
    .unwrap();
    assert!(g.next().unwrap().is_empty());
    let secret = "SYNTHETIC_DEVICE_SECRET".encode_utf16().collect::<Vec<_>>();
    let env = DeviceNameEnv {
        user: Some(secret.clone()),
        ..DeviceNameEnv::default()
    };
    assert!(!format!("{env:?}").contains(&format!("{secret:?}")));
    let mut g = DeviceNameGenerator::new(secret.clone(), env, false, limits).unwrap();
    g.next().unwrap();
    assert!(!format!("{g:?}").contains("SYNTHETIC_DEVICE_SECRET"));
    assert!(!format!("{g:?}").contains(&format!("{secret:?}")));
}
#[test]
fn printer_preflights_full_input_retained_table_and_missing_values() {
    let limits = WireLimits::default();
    let model = [0xd800, 95, 65];
    let d = printer_declaration(37, Some(&model), &limits).unwrap();
    let text = d.terminal_type.len()
        + d.user_vars
            .iter()
            .map(|v| v.name.len() + v.value.as_ref().map_or(0, Vec::len))
            .sum::<usize>();
    let raw = d
        .user_vars
        .iter()
        .map(|v| v.raw.as_ref().map_or(0, Vec::len))
        .sum::<usize>();
    assert_eq!(raw, 6);
    let exact = WireLimits {
        max_config_text_units: text,
        max_config_raw_bytes: raw,
        max_user_variables: d.user_vars.len(),
        ..limits
    };
    assert_eq!(printer_declaration(37, Some(&model), &exact).unwrap(), d);
    for resource in [
        Resource::ConfigTextUnits,
        Resource::ConfigRawBytes,
        Resource::UserVariables,
    ] {
        let mut small = exact;
        match resource {
            Resource::ConfigTextUnits => small.max_config_text_units -= 1,
            Resource::ConfigRawBytes => small.max_config_raw_bytes -= 1,
            Resource::UserVariables => small.max_user_variables -= 1,
            _ => unreachable!(),
        }
        assert!(
            matches!(printer_declaration(37,Some(&model),&small),Err(WireError::LimitExceeded{resource:r,..}) if r==resource)
        );
    }
    let mut huge = vec![65; text + 1];
    huge[0] = 95;
    assert!(matches!(
        printer_declaration(37, Some(&huge), &exact),
        Err(WireError::LimitExceeded {
            resource: Resource::ConfigTextUnits,
            ..
        })
    ));
    let no_hpt = printer_declaration(37, None, &limits).unwrap();
    let form = no_hpt
        .user_vars
        .iter()
        .find(|v| v.name == "IBMFORMFEED".encode_utf16().collect::<Vec<_>>())
        .unwrap();
    assert_eq!(form.value, None);
    assert_eq!(form.raw, None);
    let empty = printer_declaration(37, Some(&[]), &limits).unwrap();
    assert_ne!(empty, no_hpt);
    let m = empty
        .user_vars
        .iter()
        .find(|v| v.name == "IBMMFRTYPMDL".encode_utf16().collect::<Vec<_>>())
        .unwrap();
    assert_eq!(m.value, Some(vec![]));
    assert!(is_dbcs_ccsid(930));
    assert!(!is_dbcs_ccsid(300));
    assert!(!is_dbcs_ccsid(16684));
    assert!(!format!("{d:?}").contains("55296"));
}
#[test]
fn independent_missing_empty_and_unicode_keyword_measurements_match_all_names() {
    let evidence: Value = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261114-native-tn5250-wire/acs-device-missing-observations.json"
    ))
    .unwrap();
    let cases = evidence["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 9);
    for case in cases {
        let provider = if case["provider"].is_null() {
            None
        } else {
            Some(plain_units(&case["provider"]))
        };
        let mut g = DeviceNameGenerator::new(
            plain_units(&case["pattern"]),
            DeviceNameEnv {
                session: Some(vec![97]),
                computer: provider.clone(),
                user: provider,
                ..DeviceNameEnv::default()
            },
            false,
            WireLimits::default(),
        )
        .unwrap();
        let names = case["names"].as_array().unwrap();
        assert_eq!(names.len(), 3);
        for name in names {
            assert_eq!(g.next().unwrap(), plain_units(name));
        }
    }
}
