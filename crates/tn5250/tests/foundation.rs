use std::error::Error;
use ts5250_base::errors::{As400Error, ErrorCode};
use ts5250_tn5250::limits::Budget;
use ts5250_tn5250::text::{
    code_points, java_trim, low8_codepoint_heads, low8_units, trim_end_ascii_spaces, uppercase,
};
use ts5250_tn5250::{Bytes, Resource, UserVar, WireError, WireLimits};

fn units(value: &str) -> Vec<u16> {
    value.encode_utf16().collect()
}
fn all_limits(limit: usize) -> WireLimits {
    WireLimits {
        max_input_bytes: limit,
        max_record_bytes: limit,
        max_subnegotiation_bytes: limit,
        max_auth_stash_bytes: limit,
        max_outgoing_bytes: limit,
        max_events: limit,
        max_config_raw_bytes: limit,
        max_config_text_units: limit,
        max_user_variables: limit,
        max_nvt_output_bytes: limit,
    }
}
fn assert_limit(error: WireError, expected_resource: Resource, expected_limit: usize) {
    assert!(matches!(
        error,
        WireError::LimitExceeded { resource, limit }
        if resource == expected_resource && limit == expected_limit
    ));
}

#[test]
fn defaults_and_checked_limits_keep_zero_exact_and_overflow_distinct() {
    assert_eq!(
        Resource::ALL.map(|resource| WireLimits::default().limit(resource)),
        [
            1048576, 65535, 65536, 1048576, 4194304, 65536, 1048576, 65536, 4096, 65525
        ]
    );
    for resource in Resource::ALL {
        let zero = all_limits(0);
        zero.check(resource, 0).unwrap();
        assert_limit(zero.check(resource, 1).unwrap_err(), resource, 0);
        let limits = all_limits(6);
        assert_eq!(limits.checked_add(resource, 2, 4).unwrap(), 6);
        assert_limit(limits.checked_add(resource, 2, 5).unwrap_err(), resource, 6);
        assert_eq!(limits.checked_product(resource, 2, 3).unwrap(), 6);
        assert_limit(
            limits.checked_product(resource, 2, 4).unwrap_err(),
            resource,
            6,
        );
        let maximal = all_limits(usize::MAX);
        assert_eq!(
            maximal.checked_add(resource, usize::MAX, 0).unwrap(),
            usize::MAX
        );
        assert_limit(
            maximal.checked_add(resource, usize::MAX, 1).unwrap_err(),
            resource,
            usize::MAX,
        );
        assert_limit(
            maximal
                .checked_product(resource, usize::MAX, 2)
                .unwrap_err(),
            resource,
            usize::MAX,
        );
    }
}

#[test]
fn cumulative_and_composite_charges_fail_without_partial_changes() {
    let mut budget = Budget::new(all_limits(3));
    budget.charge(Resource::Events, 1).unwrap();
    budget.charge(Resource::OutgoingBytes, 2).unwrap();
    assert!(
        budget
            .charge_all(&[(Resource::Events, 1), (Resource::OutgoingBytes, 2)])
            .is_err()
    );
    assert_eq!(budget.used(Resource::Events), 1);
    assert_eq!(budget.used(Resource::OutgoingBytes), 2);
    // 同じ資源の重複指定も累積し、前半だけを受理しない。
    assert!(
        budget
            .charge_all(&[(Resource::Events, 1), (Resource::Events, 2)])
            .is_err()
    );
    assert_eq!(budget.used(Resource::Events), 1);
    budget.ensure(Resource::Events, 2).unwrap();
    assert_eq!(budget.used(Resource::Events), 1);
    assert_eq!(budget.sum(Resource::Events, 1, 1).unwrap(), 2);
    assert!(budget.sum(Resource::Events, 1, 2).is_err());
    assert_eq!(budget.product(Resource::Events, 1, 2).unwrap(), 2);
    assert!(budget.product(Resource::Events, 2, 2).is_err());
    budget.charge(Resource::AuthStashBytes, 3).unwrap();
    budget.reset(Resource::Events);
    assert_eq!(budget.used(Resource::Events), 0);
    assert_eq!(budget.used(Resource::AuthStashBytes), 3);
    assert_eq!(budget.used(Resource::OutgoingBytes), 2);
    assert!(budget.charge(Resource::AuthStashBytes, 1).is_err());
}

#[test]
fn variable_totals_include_unrequested_raw_and_shadowed_value_atomically() {
    let variables = [
        UserVar {
            name: vec![88],
            value: Some(vec![65, 66]),
            raw: Some(vec![1]),
        },
        UserVar {
            name: vec![89],
            value: None,
            raw: Some(vec![2]),
        },
    ];
    let mut limits = all_limits(10);
    limits.max_config_raw_bytes = 2;
    limits.max_config_text_units = 4;
    limits.max_user_variables = 2;
    let mut budget = Budget::new(limits);
    budget.charge_user_variables(&variables).unwrap();
    assert_eq!(budget.used(Resource::ConfigTextUnits), 4);
    assert_eq!(budget.used(Resource::ConfigRawBytes), 2);
    assert_eq!(budget.used(Resource::UserVariables), 2);
    for resource in [
        Resource::ConfigRawBytes,
        Resource::ConfigTextUnits,
        Resource::UserVariables,
    ] {
        let mut smaller = limits;
        match resource {
            Resource::ConfigRawBytes => smaller.max_config_raw_bytes -= 1,
            Resource::ConfigTextUnits => smaller.max_config_text_units -= 1,
            Resource::UserVariables => smaller.max_user_variables -= 1,
            _ => unreachable!(),
        }
        let mut budget = Budget::new(smaller);
        assert_limit(
            budget.charge_user_variables(&variables).unwrap_err(),
            resource,
            smaller.limit(resource),
        );
        assert!(Resource::ALL.into_iter().all(|r| budget.used(r) == 0));
    }
    let mut budget = Budget::new(all_limits(5));
    budget.charge(Resource::ConfigTextUnits, 2).unwrap();
    assert!(budget.charge_user_variables(&variables).is_err());
    assert_eq!(budget.used(Resource::ConfigTextUnits), 2);
    assert_eq!(budget.used(Resource::ConfigRawBytes), 0);
    assert_eq!(budget.used(Resource::UserVariables), 0);
}

#[test]
fn raw_utf16_trim_uppercase_and_byte_paths_keep_distinct_semantics() {
    let limits = WireLimits::default();
    let input = [0, 9, 32, 0xa0, 0x85, 0xd800, 65, 0xdc00, 0x3000, 32, 31];
    assert_eq!(java_trim(&input), &[0xa0, 0x85, 0xd800, 65, 0xdc00, 0x3000]);
    assert!(java_trim(&[0, 31, 32]).is_empty());
    assert!(java_trim(&[]).is_empty());
    assert_eq!(trim_end_ascii_spaces(&[32, 65, 9, 32]), &[32, 65, 9]);
    let mixed = [65, 0xd83d, 0xde00, 0xd800, 0xdc00, 0xdc00, 66];
    assert_eq!(
        code_points(&mixed).collect::<Vec<_>>(),
        [
            &[65][..],
            &[0xd83d, 0xde00],
            &[0xd800, 0xdc00],
            &[0xdc00],
            &[66]
        ]
    );
    assert_eq!(
        low8_units(&mixed, &limits, Resource::OutgoingBytes).unwrap(),
        [65, 0x3d, 0, 0, 0, 0, 66]
    );
    assert_eq!(
        low8_codepoint_heads(&mixed, &limits, Resource::OutgoingBytes).unwrap(),
        [65, 0x3d, 0, 0, 66]
    );
    let original = [0xd800, 0x00df, 0xfb03, 0x0130, 0xd801, 0xdc28, 0xdc00];
    assert_eq!(
        uppercase(&original, &limits, true).unwrap(),
        [0xd800, 83, 83, 70, 70, 73, 73, 0xd801, 0xdc00, 0xdc00]
    );
    assert_eq!(uppercase(&[0x0130], &limits, false).unwrap(), [0x0130]);
    let small = all_limits(1);
    uppercase(&[65], &small, false).unwrap();
    assert_limit(
        uppercase(&[0xdf], &small, false).unwrap_err(),
        Resource::ConfigTextUnits,
        1,
    );
    assert_limit(
        uppercase(&[65, 66], &small, false).unwrap_err(),
        Resource::ConfigTextUnits,
        1,
    );
    assert_limit(
        low8_units(&[65], &all_limits(0), Resource::OutgoingBytes).unwrap_err(),
        Resource::ConfigTextUnits,
        0,
    );
    let mut byte_limit = limits;
    byte_limit.max_outgoing_bytes = 1;
    assert!(low8_units(&[0xd83d, 0xde00], &byte_limit, Resource::OutgoingBytes).is_err());
    assert_eq!(
        low8_codepoint_heads(&[0xd83d, 0xde00], &byte_limit, Resource::OutgoingBytes).unwrap(),
        [0x3d]
    );
}

#[test]
fn saved_typed_uppercase_values_match_without_node_or_lossy_conversion() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../../contracts/tn5250-wire/fixtures.json")).unwrap();
    let mut checked = 0;
    for case in fixture["device"]["cases"].as_array().unwrap() {
        if case["operation"] != "upperDeviceName" || case["scope"] != "original_replay" {
            continue;
        }
        let input = case["args"]["items"][0]["units"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
            .collect::<Vec<_>>();
        let expected = case["outcome"]["ok"]["units"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| u16::try_from(n.as_u64().unwrap()).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(
            uppercase(&input, &WireLimits::default(), true).unwrap(),
            expected,
            "{}",
            case["id"]
        );
        checked += 1;
    }
    assert_eq!(checked, 21, "typed upperDeviceName fixture coverage");
}

#[test]
fn owned_bytes_variables_and_error_debug_do_not_echo_values() {
    let secret = "SYNTHETIC_SECRET_9";
    let secret_units = units(secret);
    let secret_bytes = secret.as_bytes().to_vec();
    let bytes = Bytes::new(secret_bytes.clone());
    let variable = UserVar {
        name: secret_units.clone(),
        value: Some(secret_units.clone()),
        raw: Some(secret_bytes.clone()),
    };
    for debug in [format!("{bytes:?}"), format!("{variable:?}")] {
        assert!(!debug.contains(secret));
        assert!(!debug.contains(&format!("{secret_units:?}")));
        assert!(!debug.contains(&format!("{secret_bytes:?}")));
    }
    assert_ne!(
        variable,
        UserVar {
            value: None,
            ..variable.clone()
        }
    );
    assert_ne!(
        UserVar::default(),
        UserVar {
            value: Some(vec![]),
            raw: Some(vec![]),
            ..UserVar::default()
        }
    );
    assert_eq!(bytes.as_slice(), secret_bytes);
    assert_eq!(bytes.clone().into_vec(), secret_bytes);
    let base = As400Error::new(ErrorCode::ProtocolError, "synthetic protocol boundary")
        .with_cause(std::io::Error::other(secret));
    let error = WireError::from(base);
    assert_eq!(error.code(), ErrorCode::ProtocolError);
    assert_eq!(error.to_string(), "synthetic protocol boundary");
    assert!(!format!("{error:?}").contains(secret));
    assert_eq!(
        error
            .source()
            .unwrap()
            .downcast_ref::<As400Error>()
            .unwrap()
            .code(),
        ErrorCode::ProtocolError
    );
    for (error, code) in [
        (
            WireError::InvalidConfig {
                field: "SYNTHETIC_SECRET_9",
            },
            ErrorCode::ConfigError,
        ),
        (WireError::Closed, ErrorCode::SessionClosed),
        (WireError::StaleAuth, ErrorCode::ProtocolError),
    ] {
        assert_eq!(error.code(), code);
        assert!(error.source().is_none());
        assert!(!error.to_string().contains(secret));
        assert!(!format!("{error:?}").contains(secret));
    }
}
