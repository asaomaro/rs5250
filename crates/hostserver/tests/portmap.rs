//! Synthetic mapper observations and independent admission boundaries; no network or vendor runtime.
use serde_json::Value;
use std::error::Error as _;
use ts5250_hostserver::{
    handshake::Service,
    portmap::{Error, MAPPER_PORT, Security, Target, decode_reply},
};

/// Read the single numeric owner; observation rows are not separate Rust test cases.
fn observations() -> Value {
    serde_json::from_str(include_str!("data/port_mapper.json")).unwrap()
}
/// The source's numeric service labels are fixture metadata, not an accepted public service API.
fn target(value: u64) -> Option<Target> {
    match value {
        0 => Some(Target::General(Service::File)),
        1 => Some(Target::General(Service::Print)),
        2 => Some(Target::General(Service::Command)),
        3 => Some(Target::General(Service::DataQueue)),
        4 => Some(Target::General(Service::Database)),
        5 => None, // DDM has a separate bootstrap and is deliberately outside Target.
        6 => Some(Target::General(Service::Central)),
        7 => Some(Target::Signon),
        _ => panic!("unknown fixture service"),
    }
}
/// Convert only synthetic fixture bytes, with no lossy narrowing.
fn numeric(bytes: &Value) -> Vec<u8> {
    bytes
        .as_array()
        .unwrap()
        .iter()
        .map(|byte| u8::try_from(byte.as_u64().unwrap()).unwrap())
        .collect()
}

#[test]
fn explicit_service_names_are_complete_borrowed_requests() {
    assert_eq!(MAPPER_PORT, 449);
    let names: [(Target, &[u8], &[u8]); 7] = [
        (Target::Signon, b"as-signon", b"as-signon-s"),
        (Target::General(Service::File), b"as-file", b"as-file-s"),
        (
            Target::General(Service::Print),
            b"as-netprt",
            b"as-netprt-s",
        ),
        (
            Target::General(Service::Command),
            b"as-rmtcmd",
            b"as-rmtcmd-s",
        ),
        (
            Target::General(Service::DataQueue),
            b"as-dtaq",
            b"as-dtaq-s",
        ),
        (
            Target::General(Service::Database),
            b"as-database",
            b"as-database-s",
        ),
        (
            Target::General(Service::Central),
            b"as-central",
            b"as-central-s",
        ),
    ];
    for (target, plain, tls) in names {
        let borrowed: &'static [u8] = target.request_bytes(Security::Plaintext);
        assert!(borrowed == plain);
        assert!(target.request_bytes(Security::Tls) == tls);
    }
}

#[test]
fn source_requests_match_for_supported_targets_without_admitting_ddm() {
    let data = observations();
    let mut admitted = 0;
    let mut excluded = 0;
    for row in data["requests"].as_array().unwrap() {
        let Some(target) = target(row["service"].as_u64().unwrap()) else {
            excluded += 1;
            continue;
        };
        let security = if row["tls"].as_bool().unwrap() {
            Security::Tls
        } else {
            Security::Plaintext
        };
        assert!(target.request_bytes(security) == numeric(&row["bytes"]));
        admitted += 1;
    }
    assert_eq!((admitted, excluded), (28, 4));
}

#[test]
fn source_replies_distinguish_native_port_admission_from_signed_source_results() {
    let data = observations();
    let (mut accepted, mut invalid_port, mut rejected, mut cuts) = (0, 0, 0, 0);
    for row in data["replies"].as_array().unwrap() {
        if let Some(cut) = row["cut"].as_u64() {
            let complete = [43, 0, 0, 1, 193];
            assert_eq!(
                decode_reply(&complete[..usize::try_from(cut).unwrap()]),
                Err(Error::Length)
            );
            cuts += 1;
            continue;
        }
        let bytes = numeric(&row["bytes"]);
        let source_value = row["value"].as_i64().unwrap();
        if row["lead"].as_u64().unwrap() != 43 {
            assert!(row["result"].is_null() && row["exception"].is_string());
            assert_eq!(decode_reply(&bytes), Err(Error::Rejected));
            rejected += 1;
        } else {
            assert_eq!(row["result"].as_i64().unwrap(), source_value);
            assert!(row["exception"].is_null());
            if (1..=65535).contains(&source_value) {
                assert_eq!(i64::from(decode_reply(&bytes).unwrap().get()), source_value);
                accepted += 1;
            } else {
                // Source returns these signed integers; a native socket port must reject them.
                assert_eq!(decode_reply(&bytes), Err(Error::InvalidPort));
                invalid_port += 1;
            }
        }
    }
    assert_eq!((accepted, invalid_port, rejected, cuts), (6, 8, 28, 10));
}

#[test]
fn independent_reply_boundaries_and_fixed_failures_do_not_retain_input() {
    assert_eq!(decode_reply(&[43, 0, 0, 0, 1]).unwrap().get(), 1);
    assert_eq!(decode_reply(&[43, 0, 0, 255, 255]).unwrap().get(), 65535);
    assert_eq!(decode_reply(&[43, 0, 0, 1, 193]).unwrap().get(), 449);
    for bytes in [
        [43, 0, 0, 0, 0],
        [43, 0, 1, 0, 0],
        [43, 255, 255, 255, 255],
        [43, 128, 0, 0, 0],
    ] {
        assert_eq!(decode_reply(&bytes), Err(Error::InvalidPort));
    }
    for lead in 0..=255u8 {
        if lead != b'+' {
            assert_eq!(decode_reply(&[lead, 0, 0, 0, 1]), Err(Error::Rejected));
        }
    }
    let complete = [43, 0, 0, 0, 1];
    for cut in 0..5 {
        assert_eq!(decode_reply(&complete[..cut]), Err(Error::Length));
    }
    assert_eq!(decode_reply(&[43, 0, 0, 0, 1, 0]), Err(Error::Length));
    assert_eq!(decode_reply(&[0; 6]), Err(Error::Length));
    for (error, text) in [
        (Error::Length, "length"),
        (Error::Rejected, "rejected"),
        (Error::InvalidPort, "invalid_port"),
    ] {
        assert_eq!(format!("{error:?}"), text);
        assert_eq!(error.to_string(), text);
        assert_eq!(error.code(), text);
        assert!(error.source().is_none());
    }
}
