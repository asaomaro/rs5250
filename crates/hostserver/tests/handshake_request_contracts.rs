//! Requests are checked against synthetic source bytes and independent field expectations, without I/O.
use serde_json::Value;
use ts5250_hostserver::{
    auth::{AdditionalFactor, PasswordLevel, Seed, Substitute, UserId},
    error::{Error, ErrorKind},
    handshake::{
        CloseService, Service, encode_close, encode_seed_exchange, encode_signon,
        encode_signon_attributes, encode_start_service,
    },
    limits::WireLimits,
    secret::SecretBytes,
    wire::FrameView,
};

fn reject<T>(result: Result<T, Error>, kind: ErrorKind) {
    match result {
        Err(error) => assert_eq!(error.kind(), kind),
        Ok(_) => panic!("unsupported request accepted"),
    }
}
fn numeric(value: &Value) -> Vec<u8> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
        .collect()
}
fn id(value: &Value) -> u16 {
    u16::try_from(value.as_u64().unwrap()).unwrap()
}
fn substitute(length: usize) -> Substitute {
    let level = match length {
        8 => PasswordLevel::Level0,
        20 => PasswordLevel::Level2,
        64 => PasswordLevel::Level4,
        _ => panic!("invalid fixture substitute length"),
    };
    Substitute::from_bytes(level, (1..=length).map(|b| b as u8).collect()).unwrap()
}

#[test]
fn source_requests_match_all_supported_frames_and_explicitly_reject_lossy_variants() {
    let common: Value =
        serde_json::from_str(include_str!("data/acs-common-messages.json")).unwrap();
    let more: Value = serde_json::from_str(include_str!("data/acs-more-messages.json")).unwrap();
    assert_eq!(common.as_array().unwrap().len(), 42);
    assert_eq!(more.as_array().unwrap().len(), 11);
    let limits = WireLimits::default();
    let user = UserId::new("USER").unwrap();
    let factor = AdditionalFactor::new("AB".to_owned()).unwrap();
    let seed = Seed::new([1, 2, 3, 4, 5, 6, 7, 8]);
    // Only the source's time-generated template bytes were normalized; explicit seeds never consult a clock.
    let normalized_time_seed = Seed::new([0; 8]);
    let mut matched = 0;
    let mut unsupported_service = 0;
    let mut unsupported_factor = 0;
    for (index, row) in common.as_array().unwrap().iter().enumerate() {
        let result = match row["kind"].as_u64().unwrap() {
            0 => {
                if id(&row["server_id"]) != 0xe009 {
                    reject(
                        Service::try_from(id(&row["server_id"])),
                        ErrorKind::UnsupportedService,
                    );
                    unsupported_service += 1;
                    continue;
                }
                encode_signon_attributes(
                    if row["seed"].as_bool().unwrap() {
                        Some(&seed)
                    } else {
                        None
                    },
                    0,
                    limits,
                )
            }
            1 => {
                assert!(numeric(&row["normalized_time_seed_range"]) == [20, 28]);
                encode_seed_exchange(
                    Service::try_from(id(&row["server_id"])).unwrap(),
                    &normalized_time_seed,
                    0,
                    limits,
                )
            }
            2 => {
                let auth = substitute(row["length"].as_u64().unwrap() as usize);
                let server_level = id(&row["server_level"]);
                let factor = if row["factor_supplied"].as_bool().unwrap() {
                    Some(&factor)
                } else {
                    None
                };
                let result = encode_signon(&user, &auth, server_level, factor, 0, limits);
                if factor.is_some() && server_level < 18 {
                    reject(result, ErrorKind::UnsupportedFactor);
                    unsupported_factor += 1;
                    continue;
                }
                result
            }
            3 => encode_start_service(
                Service::try_from(id(&row["server_id"])).unwrap(),
                &user,
                &substitute(row["length"].as_u64().unwrap() as usize),
                None,
                None,
                0,
                limits,
            ),
            _ => panic!("unknown fixture family"),
        };
        assert!(
            result.unwrap().expose() == numeric(&row["bytes"]),
            "common row={index}"
        );
        matched += 1;
    }
    for (index, row) in more.as_array().unwrap().iter().enumerate() {
        let result = match row["kind"].as_str().unwrap() {
            "seed" => {
                assert!(numeric(&row["normalized_time_seed_range"]) == [20, 28]);
                encode_seed_exchange(
                    Service::try_from(id(&row["server"])).unwrap(),
                    &normalized_time_seed,
                    0,
                    limits,
                )
            }
            "start" | "start_factor" => {
                let auth = substitute(row["auth_length"].as_u64().unwrap() as usize);
                let supplied = if row["kind"] == "start_factor" {
                    Some(&factor)
                } else {
                    None
                };
                encode_start_service(
                    Service::try_from(id(&row["server"])).unwrap(),
                    &user,
                    &auth,
                    supplied,
                    Some(true),
                    0,
                    limits,
                )
            }
            "close" => encode_close(
                CloseService::try_from(id(&row["server"])).unwrap(),
                0,
                limits,
            ),
            _ => panic!("unknown fixture family"),
        };
        assert!(
            result.unwrap().expose() == numeric(&row["frame"]),
            "more row={index}"
        );
        matched += 1;
    }
    assert_eq!(
        (matched, unsupported_service, unsupported_factor),
        (45, 2, 6)
    );
}

#[test]
fn service_domains_do_not_admit_signon_hostconnection_or_arbitrary_close_ids() {
    let mut services = 0;
    let mut closes = 0;
    for number in 0u16..=u16::MAX {
        match number {
            0xe000 | 0xe002 | 0xe003 | 0xe004 | 0xe007 | 0xe008 => {
                assert_eq!(Service::try_from(number).unwrap().server_id(), number);
                services += 1;
            }
            _ => reject(Service::try_from(number), ErrorKind::UnsupportedService),
        }
        match number {
            0xe000 | 0xe004 | 0xe008 | 0xe009 => {
                assert_eq!(CloseService::try_from(number).unwrap().server_id(), number);
                closes += 1;
            }
            _ => reject(
                CloseService::try_from(number),
                ErrorKind::UnsupportedService,
            ),
        }
    }
    assert_eq!((services, closes), (6, 4));
}

#[test]
fn all_levels_and_services_keep_auth_type_template_and_parameter_order() {
    let user = UserId::new("USER").unwrap();
    for level in 0u8..=4 {
        let level = PasswordLevel::try_from(level).unwrap();
        reject(
            Substitute::from_bytes(level, vec![0; level.substitute_len() - 1]),
            ErrorKind::InvalidSubstitute,
        );
        let auth = Substitute::from_bytes(level, vec![0x55; level.substitute_len()]).unwrap();
        let expected_type = match level.number() {
            0 | 1 => 1,
            2 | 3 => 3,
            _ => 7,
        };
        let signon =
            encode_signon(&user, &auth, 5, None, 0xdeadbeef, WireLimits::default()).unwrap();
        let frame = FrameView::parse_exact(signon.expose(), WireLimits::default()).unwrap();
        let header = frame.header();
        assert_eq!(
            (
                header.server_id(),
                header.request_id(),
                header.attributes(),
                header.instance(),
                header.correlation()
            ),
            (0xe009, 0x7004, 0, 0, 0xdeadbeef)
        );
        assert!(frame.expose_template() == [expected_type]);
        assert_eq!(header.total_length() as usize, 60 + auth.expose().len());
        let entries: Vec<_> = frame.parameters().unwrap().collect();
        assert_eq!(
            entries.iter().map(|p| p.code_point()).collect::<Vec<_>>(),
            [0x1113, 0x1105, 0x1104, 0x1128]
        );
        assert!(entries[0].expose_data() == [0, 0, 4, 176]);
        assert!(entries[1].expose_data() == auth.expose());
        assert!(entries[2].expose_data() == user.expose_wire());
        assert!(entries[3].expose_data() == [1]);
        for service in [
            Service::Central,
            Service::File,
            Service::Print,
            Service::Database,
            Service::DataQueue,
            Service::Command,
        ] {
            let encoded = encode_start_service(
                service,
                &user,
                &auth,
                None,
                None,
                0xdeadbeef,
                WireLimits::default(),
            )
            .unwrap();
            let frame = FrameView::parse_exact(encoded.expose(), WireLimits::default()).unwrap();
            let h = frame.header();
            assert_eq!(
                (
                    h.server_id(),
                    h.request_id(),
                    h.attributes(),
                    h.instance(),
                    h.correlation()
                ),
                (service.server_id(), 0x7002, 0x0200, 0, 0xdeadbeef)
            );
            assert_eq!(h.total_length() as usize, 44 + auth.expose().len());
            assert!(frame.expose_template() == [expected_type, 1]);
            assert_eq!(
                frame
                    .parameters()
                    .unwrap()
                    .map(|p| p.code_point())
                    .collect::<Vec<_>>(),
                [0x1105, 0x1104]
            );
        }
    }
}

#[test]
fn signon_factor_server_level_boundaries_do_not_silently_omit_supplied_input() {
    let user = UserId::new("USER").unwrap();
    let auth = substitute(20);
    let factor = AdditionalFactor::new("é😀".to_owned()).unwrap();
    for level in [4, 5, 17, 18] {
        let ordinary =
            encode_signon(&user, &auth, level, None, 123, WireLimits::default()).unwrap();
        let frame = FrameView::parse_exact(ordinary.expose(), WireLimits::default()).unwrap();
        assert_eq!(
            frame.parameters().unwrap().len(),
            if level < 5 { 3 } else { 4 }
        );
        let result = encode_signon(
            &user,
            &auth,
            level,
            Some(&factor),
            123,
            WireLimits::default(),
        );
        if level < 18 {
            reject(result, ErrorKind::UnsupportedFactor);
            continue;
        }
        let result = result.unwrap();
        let frame = FrameView::parse_exact(result.expose(), WireLimits::default()).unwrap();
        let last = frame.parameters().unwrap().last().unwrap();
        assert_eq!(last.code_point(), 0x112f);
        assert!(last.expose_data() == [0, 0, 4, 184, 195, 169, 240, 159, 152, 128]);
    }
    reject(
        encode_signon(
            &user,
            &auth,
            17,
            Some(&factor),
            0,
            WireLimits::new(20, 0, 0).unwrap(),
        ),
        ErrorKind::UnsupportedFactor,
    );
}

#[test]
fn start_factor_requires_explicit_support_and_preserves_the_full_utf8_bound() {
    let user = UserId::new("USER").unwrap();
    let auth = substitute(64);
    let factor = AdditionalFactor::new("😀".repeat(1024)).unwrap();
    for service in [
        Service::Central,
        Service::File,
        Service::Print,
        Service::Database,
        Service::DataQueue,
        Service::Command,
    ] {
        for support in [None, Some(false), Some(true)] {
            assert!(
                encode_start_service(
                    service,
                    &user,
                    &auth,
                    None,
                    support,
                    1,
                    WireLimits::default()
                )
                .is_ok()
            );
            let result = encode_start_service(
                service,
                &user,
                &auth,
                Some(&factor),
                support,
                1,
                WireLimits::default(),
            );
            if support != Some(true) {
                reject(result, ErrorKind::UnsupportedFactor);
                continue;
            }
            let result = result.unwrap();
            let frame = FrameView::parse_exact(result.expose(), WireLimits::default()).unwrap();
            let entries: Vec<_> = frame.parameters().unwrap().collect();
            assert_eq!(
                entries.iter().map(|p| p.code_point()).collect::<Vec<_>>(),
                [0x1105, 0x1104, 0x112f]
            );
            assert_eq!(entries[2].expose_data().len(), 4100);
            assert!(entries[2].expose_data()[..4] == [0, 0, 4, 184]);
            assert!(entries[2].expose_data()[4..] == *factor.expose().as_bytes());
        }
    }
    let signon = encode_signon(&user, &auth, 18, Some(&factor), 1, WireLimits::default()).unwrap();
    assert_eq!(
        FrameView::parse_exact(signon.expose(), WireLimits::default())
            .unwrap()
            .parameters()
            .unwrap()
            .last()
            .unwrap()
            .expose_data()
            .len(),
        4100
    );
    let embedded = AdditionalFactor::new("A\0😀".to_owned()).unwrap();
    let request = encode_start_service(
        Service::Database,
        &user,
        &auth,
        Some(&embedded),
        Some(true),
        1,
        WireLimits::default(),
    )
    .unwrap();
    let frame = FrameView::parse_exact(request.expose(), WireLimits::default()).unwrap();
    assert!(
        frame.parameters().unwrap().last().unwrap().expose_data()
            == [0, 0, 4, 184, 65, 0, 240, 159, 152, 128]
    );
}

#[test]
fn explicit_nonzero_seed_and_correlation_are_not_time_normalized_by_the_encoder() {
    let seed = Seed::new([8, 7, 6, 5, 4, 3, 2, 1]);
    for service in [
        Service::Central,
        Service::File,
        Service::Print,
        Service::Database,
        Service::DataQueue,
        Service::Command,
    ] {
        let result =
            encode_seed_exchange(service, &seed, 0x12345678, WireLimits::default()).unwrap();
        let mut expected = [
            0, 0, 0, 28, 3, 0, 0, 0, 0, 0, 0, 0, 18, 52, 86, 120, 0, 8, 112, 1, 8, 7, 6, 5, 4, 3,
            2, 1,
        ];
        expected[6..8].copy_from_slice(&service.server_id().to_be_bytes());
        assert!(result.expose() == expected);
    }
    let attrs = encode_signon_attributes(Some(&seed), 0x12345678, WireLimits::default()).unwrap();
    let frame = FrameView::parse_exact(attrs.expose(), WireLimits::default()).unwrap();
    assert_eq!(frame.header().correlation(), 0x12345678);
    assert!(frame.parameters().unwrap().last().unwrap().expose_data() == seed.expose());
}

fn budget_boundaries(encode: impl Fn(WireLimits) -> Result<SecretBytes, Error>) {
    let result = encode(WireLimits::default()).unwrap();
    let frame = FrameView::parse_exact(result.expose(), WireLimits::default()).unwrap();
    let count = u16::try_from(frame.parameters().unwrap().len()).unwrap();
    let exact = WireLimits::new(result.len(), count, 0).unwrap();
    assert!(encode(exact).unwrap().expose() == result.expose());
    if result.len() > 20 {
        reject(
            encode(WireLimits::new(result.len() - 1, count, 0).unwrap()),
            ErrorKind::FrameLimit,
        );
    }
    if count > 0 {
        reject(
            encode(WireLimits::new(result.len(), count - 1, 0).unwrap()),
            ErrorKind::ParameterLimit,
        );
        reject(
            encode(WireLimits::new(result.len(), 0, 0).unwrap()),
            ErrorKind::ParameterLimit,
        );
    }
}

#[test]
fn every_request_path_obeys_shared_frame_and_parameter_preflight() {
    let user = UserId::new("USER").unwrap();
    let auth = substitute(64);
    let factor = AdditionalFactor::new("AB".to_owned()).unwrap();
    let seed = Seed::new([0; 8]);
    budget_boundaries(|limit| encode_signon_attributes(None, 1, limit));
    budget_boundaries(|limit| encode_signon_attributes(Some(&seed), 1, limit));
    budget_boundaries(|limit| encode_seed_exchange(Service::Database, &seed, 1, limit));
    budget_boundaries(|limit| encode_signon(&user, &auth, 4, None, 1, limit));
    budget_boundaries(|limit| encode_signon(&user, &auth, 5, None, 1, limit));
    budget_boundaries(|limit| encode_signon(&user, &auth, 18, Some(&factor), 1, limit));
    budget_boundaries(|limit| {
        encode_start_service(Service::Command, &user, &auth, None, None, 1, limit)
    });
    budget_boundaries(|limit| {
        encode_start_service(
            Service::Command,
            &user,
            &auth,
            Some(&factor),
            Some(true),
            1,
            limit,
        )
    });
    for service in [
        CloseService::Central,
        CloseService::Database,
        CloseService::Command,
        CloseService::Signon,
    ] {
        budget_boundaries(|limit| encode_close(service, 1, limit));
    }
}

#[test]
fn request_results_and_failures_never_format_user_factor_seed_or_substitute() {
    let user = UserId::new("CANARY").unwrap();
    let factor = AdditionalFactor::new("SYNTHETIC_PRIVATE_FACTOR".to_owned()).unwrap();
    let auth = Substitute::from_bytes(PasswordLevel::Level0, b"SECRET!!".to_vec()).unwrap();
    let seed = Seed::new(*b"SEED!!!!");
    for result in [
        encode_signon_attributes(Some(&seed), 0, WireLimits::default()),
        encode_seed_exchange(Service::File, &seed, 0, WireLimits::default()),
        encode_signon(&user, &auth, 18, Some(&factor), 0, WireLimits::default()),
        encode_start_service(
            Service::Print,
            &user,
            &auth,
            Some(&factor),
            Some(true),
            0,
            WireLimits::default(),
        ),
    ] {
        let result = result.unwrap();
        assert_eq!(format!("{result:?}"), "SecretBytes { redacted }");
        assert_eq!(format!("{result}"), "SecretBytes { redacted }");
    }
    let error =
        encode_signon(&user, &auth, 17, Some(&factor), 0, WireLimits::default()).unwrap_err();
    assert_eq!(format!("{error:?}"), "unsupported_factor");
    assert_eq!(format!("{error}"), "unsupported_factor");
}
