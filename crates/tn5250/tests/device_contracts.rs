mod support;
use serde_json::Value;
use support::size;
use ts5250_tn5250::telnet::device_name::{DeviceNameEnv, DeviceNameGenerator};
use ts5250_tn5250::terminal_type::{
    ScreenSize, is_dbcs_ccsid, printer_declaration, printer_terminal_type_for, terminal_type_for,
};
use ts5250_tn5250::{Resource, WireError, WireLimits};
#[test]
fn fixed_names_never_get_numeric_or_appended_retry_suffixes() {
    // wire-cleanup-evidence.json: root measured TERM/DEV9/DEV99 unchanged via two ACS paths.
    for name in [
        "TERM",
        "DEV9",
        "DEV99",
        "FIXED",
        "DEV009",
        "日123",
        "DEV\n123",
        "123456789012345678901234567890",
    ] {
        let units: Vec<_> = name.encode_utf16().collect();
        let mut generator = DeviceNameGenerator::new(
            units.clone(),
            DeviceNameEnv::default(),
            WireLimits::default(),
        )
        .unwrap();
        assert_eq!(generator.current(), None);
        assert!(!generator.can_retry());
        for _ in 0..5 {
            assert_eq!(generator.next().unwrap(), units);
            assert_eq!(generator.current(), Some(units.as_slice()));
            assert!(!generator.can_retry());
        }
    }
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
        let mut g =
            DeviceNameGenerator::new(plain_units(&input["pattern"]), env, WireLimits::default())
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
            limits
        ),
        Err(WireError::InvalidConfig { .. })
    ));
    let mut zero = limits;
    zero.max_config_text_units = 0;
    assert!(matches!(
        DeviceNameGenerator::new(vec![], DeviceNameEnv::default(), zero),
        Err(WireError::LimitExceeded {
            resource: Resource::ConfigTextUnits,
            limit: 0
        })
    ));
    let tiny = WireLimits {
        max_config_text_units: 2,
        ..limits
    };
    let mut empty = DeviceNameGenerator::new(vec![], DeviceNameEnv::default(), tiny).unwrap();
    assert!(empty.next().unwrap().is_empty());
    let total = WireLimits {
        max_config_text_units: 3,
        ..limits
    };
    let mut exact = DeviceNameGenerator::new(vec![65], DeviceNameEnv::default(), total).unwrap();
    assert_eq!(exact.next().unwrap(), [65]);
    let mut over = DeviceNameGenerator::new(vec![65, 66], DeviceNameEnv::default(), total).unwrap();
    for _ in 0..2 {
        assert!(matches!(
            over.next(),
            Err(WireError::LimitExceeded {
                resource: Resource::ConfigTextUnits,
                limit: 3
            })
        ));
        assert_eq!(over.current(), None);
        assert!(!over.can_retry());
    }
    assert!(matches!(
        DeviceNameGenerator::new(
            "ABCDEFGHIJK&USERN".encode_utf16().collect(),
            DeviceNameEnv {
                user: Some(vec![65]),
                ..DeviceNameEnv::default()
            },
            limits,
        ),
        Err(WireError::InvalidConfig { .. })
    ));
    assert!(matches!(
        DeviceNameGenerator::new(
            "ABCDEFGHIJK+&COMPN".encode_utf16().collect(),
            DeviceNameEnv {
                computer: Some(vec![65]),
                ..DeviceNameEnv::default()
            },
            limits,
        ),
        Err(WireError::InvalidConfig { .. })
    ));
    let mut missing = DeviceNameGenerator::new(
        "&USERN".encode_utf16().collect(),
        DeviceNameEnv::default(),
        limits,
    )
    .unwrap();
    assert_eq!(
        missing.next().unwrap(),
        "&USERN".encode_utf16().collect::<Vec<_>>()
    );
    assert!(!missing.can_retry());
    let mut empty_value = DeviceNameGenerator::new(
        "&USERN".encode_utf16().collect(),
        DeviceNameEnv {
            user: Some(vec![]),
            ..DeviceNameEnv::default()
        },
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
    let mut g = DeviceNameGenerator::new(secret.clone(), env, limits).unwrap();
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

#[test]
fn display_and_printer_declarations_follow_geometry_dbcs_and_hpt() {
    for ccsid in [930, 939, 1399, 931, 5035, 5026] {
        assert!(is_dbcs_ccsid(ccsid));
        for size in [ScreenSize::Size24x80, ScreenSize::Size27x132] {
            assert_eq!(terminal_type_for(ccsid, size), "IBM-5555-C01");
        }
        assert_eq!(printer_terminal_type_for(ccsid, false), "IBM-5553-B01");
        assert_eq!(printer_terminal_type_for(ccsid, true), "IBM-3812-1");
    }
    for ccsid in [37, 273, 290, 1027, 300, 16684, 0] {
        assert!(!is_dbcs_ccsid(ccsid));
        assert_eq!(
            terminal_type_for(ccsid, ScreenSize::Size24x80),
            "IBM-3179-2"
        );
        assert_eq!(
            terminal_type_for(ccsid, ScreenSize::Size27x132),
            "IBM-3477-FC"
        );
        for hpt in [false, true] {
            assert_eq!(printer_terminal_type_for(ccsid, hpt), "IBM-3812-1");
        }
    }
}
