//! Public response ownership and malformed-boundary contracts. No external runtime or live data.
use serde_json::Value;
use ts5250_hostserver::{
    auth::PasswordLevel,
    error::{Error, ErrorKind},
    handshake::{self, ReplyStatus, Service},
    limits::WireLimits,
    secret::SecretBytes,
};
const CORRELATION: u32 = 0x12345678;
const VERSION: [u8; 4] = [0, 7, 5, 0];
const LEVEL: [u8; 2] = [0, 18];

fn reject<T>(result: Result<T, Error>, kind: ErrorKind) {
    match result {
        Err(error) => assert_eq!(error.kind(), kind),
        Ok(_) => panic!("invalid reply accepted"),
    }
}
/// Independent synthetic constructor writes every header/LL field, rather than using the production encoder.
fn frame(server: u16, reply: u16, template: &[u8], parameters: &[(u16, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&0x4321u16.to_be_bytes());
    out.extend_from_slice(&server.to_be_bytes());
    out.extend_from_slice(&0xaabbccddu32.to_be_bytes());
    out.extend_from_slice(&CORRELATION.to_be_bytes());
    out.extend_from_slice(&(template.len() as u16).to_be_bytes());
    out.extend_from_slice(&reply.to_be_bytes());
    out.extend_from_slice(template);
    for &(cp, data) in parameters {
        out.extend_from_slice(&((6 + data.len()) as u32).to_be_bytes());
        out.extend_from_slice(&cp.to_be_bytes());
        out.extend_from_slice(data);
    }
    let length = out.len() as u32;
    out[..4].copy_from_slice(&length.to_be_bytes());
    out
}
fn attributes(extra: &[(u16, &[u8])]) -> Vec<u8> {
    let mut params = vec![(0x1101, VERSION.as_slice()), (0x1102, LEVEL.as_slice())];
    params.extend_from_slice(extra);
    frame(0xe009, 0xf003, &[0; 4], &params)
}
fn raw(bytes: Vec<u8>) -> SecretBytes {
    SecretBytes::new(bytes)
}
fn normal(kind: usize) -> Vec<u8> {
    match kind {
        0 => attributes(&[]),
        1 => frame(0xe004, 0xf001, &[0; 12], &[]),
        2 => frame(0xe009, 0xf004, &[0; 4], &[]),
        3 => frame(0xe008, 0xf002, &[0; 4], &[]),
        _ => unreachable!(),
    }
}
fn decode(kind: usize, bytes: Vec<u8>, limits: WireLimits) -> Result<(), Error> {
    match kind {
        0 => handshake::decode_attributes(raw(bytes), CORRELATION, limits).map(|_| ()),
        1 => handshake::decode_seed_exchange(raw(bytes), Service::Database, CORRELATION, limits)
            .map(|_| ()),
        2 => handshake::decode_signon(raw(bytes), CORRELATION, limits).map(|_| ()),
        3 => handshake::decode_start_service(raw(bytes), Service::Command, CORRELATION, limits)
            .map(|_| ()),
        _ => unreachable!(),
    }
}
fn synthetic(kind: usize, params: &[(u16, &[u8])]) -> Vec<u8> {
    match kind {
        0 => frame(0xe009, 0xf003, &1u32.to_be_bytes(), params),
        1 => frame(0xe004, 0xf001, &1u32.to_be_bytes(), params),
        2 => frame(0xe009, 0xf004, &1u32.to_be_bytes(), params),
        3 => frame(0xe008, 0xf002, &1u32.to_be_bytes(), params),
        _ => unreachable!(),
    }
}

#[test]
fn observed_attributes_use_cp_lookup_and_keep_absence_unknowns_and_native_rejections() {
    let rows: Value =
        serde_json::from_str(include_str!("data/acs-attribute-replies.json")).unwrap();
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 6);
    let mut accepted = 0;
    for (index, row) in rows.iter().enumerate() {
        let bytes: Vec<_> = row["frame"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
            .collect();
        let result = handshake::decode_attributes(raw(bytes), 0, WireLimits::default());
        if index == 2 {
            reject(result, ErrorKind::DuplicateParameter);
            continue;
        }
        if index == 5 {
            reject(result, ErrorKind::MissingParameter);
            continue;
        }
        let reply = result.unwrap();
        accepted += 1;
        assert_eq!(reply.status(), ReplyStatus::Success);
        assert_eq!(
            (reply.version(), reply.server_level()),
            (Some(0x00070500), Some(18))
        );
        assert_eq!(
            reply.password_level(),
            if index == 3 { None } else { Some(4) }
        );
        assert_eq!(reply.mfa(), Some(true));
        assert!(reply.expose_seed().unwrap() == &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(reply.diagnostic_count(), 0);
        let unknown: Vec<_> = reply.unknown_parameters().collect();
        if index == 4 {
            assert_eq!(unknown.len(), 1);
            assert_eq!(unknown[0].code_point(), 0x7777);
            assert!(unknown[0].expose_data() == [9, 8, 7]);
        } else {
            assert!(unknown.is_empty());
        }
    }
    assert_eq!(accepted, 4);
}

#[test]
fn optional_attribute_fields_and_host_failure_are_not_invented_or_reclassified() {
    let reply =
        handshake::decode_attributes(raw(attributes(&[])), CORRELATION, WireLimits::default())
            .unwrap();
    assert!(
        reply.expose_seed().is_none()
            && reply.password_level().is_none()
            && reply.mfa().is_none()
            && reply.job().is_none()
    );
    let data = attributes(&[
        (0x1119, &[255]),
        (0x112e, &[0]),
        (0x111f, &[0, 0, 4, 184, 0xff, 0]),
    ]);
    let reply =
        handshake::decode_attributes(raw(data), CORRELATION, WireLimits::default()).unwrap();
    assert_eq!(reply.password_level(), Some(255));
    reject(
        PasswordLevel::try_from(reply.password_level().unwrap()),
        ErrorKind::UnsupportedLevel,
    );
    assert_eq!(reply.mfa(), Some(false));
    let job = reply.job().unwrap();
    assert_eq!(job.ccsid(), 1208);
    assert!(job.expose() == [0xff, 0]);
    let failed = handshake::decode_attributes(
        raw(frame(0xe009, 0xf003, &0xdeadbeefu32.to_be_bytes(), &[])),
        CORRELATION,
        WireLimits::default(),
    )
    .unwrap();
    assert_eq!(failed.status(), ReplyStatus::HostFailure(0xdeadbeef));
    assert_eq!(failed.status().return_code(), 0xdeadbeef);
    assert!(failed.version().is_none() && failed.server_level().is_none());
    let missing = frame(0xe009, 0xf003, &[0; 4], &[(0x1102, &LEVEL)]);
    reject(
        handshake::decode_attributes(raw(missing), CORRELATION, WireLimits::default()),
        ErrorKind::MissingParameter,
    );
}

#[test]
fn all_reply_kinds_reject_every_cut_mismatched_header_and_wrong_template() {
    for kind in 0..4 {
        let good = normal(kind);
        for cut in 0..good.len() {
            reject(
                decode(kind, good[..cut].to_vec(), WireLimits::default()),
                ErrorKind::Truncated,
            );
        }
        for at in [7, 15, 19] {
            let mut bad = good.clone();
            bad[at] ^= 1;
            reject(
                decode(kind, bad, WireLimits::default()),
                ErrorKind::UnexpectedReply,
            );
        }
        let mut trailing = good.clone();
        trailing.push(0);
        reject(
            decode(kind, trailing, WireLimits::default()),
            ErrorKind::TrailingData,
        );
        let mut wrong = good.clone();
        wrong[16..18].copy_from_slice(&8u16.to_be_bytes());
        // Seed and attributes have enough body for this template; empty signon/start need a new body.
        if good.len() >= 28 {
            reject(
                decode(kind, wrong, WireLimits::default()),
                ErrorKind::InvalidLength,
            );
        }
        let exact = WireLimits::new(good.len(), 2, 0).unwrap();
        assert!(decode(kind, good.clone(), exact).is_ok());
        reject(
            decode(
                kind,
                good.clone(),
                WireLimits::new(good.len() - 1, 2, 0).unwrap(),
            ),
            ErrorKind::FrameLimit,
        );
        let reply_header = if kind == 0 {
            (0xe009, 0xf003)
        } else if kind == 1 {
            (0xe004, 0xf001)
        } else if kind == 2 {
            (0xe009, 0xf004)
        } else {
            (0xe008, 0xf002)
        };
        reject(
            decode(
                kind,
                frame(reply_header.0, reply_header.1, &[0; 8], &[]),
                WireLimits::default(),
            ),
            ErrorKind::InvalidLength,
        );
    }
}

#[test]
fn seed_status_template_mfa_and_attributes_remain_explicit_for_all_services() {
    for service in [
        Service::Central,
        Service::File,
        Service::Print,
        Service::Database,
        Service::DataQueue,
        Service::Command,
    ] {
        for rc in [0u32, 0x0003000b] {
            for has_seed in [false, true] {
                let mut template = rc.to_be_bytes().to_vec();
                if has_seed {
                    template.extend_from_slice(&[8, 7, 6, 5, 4, 3, 2, 1]);
                }
                let result = handshake::decode_seed_exchange(
                    raw(frame(
                        service.server_id(),
                        0xf001,
                        &template,
                        &[(0x112e, &[1])],
                    )),
                    service,
                    CORRELATION,
                    WireLimits::default(),
                );
                if rc == 0 && !has_seed {
                    reject(result, ErrorKind::InvalidLength);
                    continue;
                }
                let reply = result.unwrap();
                assert_eq!(reply.status().return_code(), rc);
                assert_eq!(reply.mfa(), Some(true));
                assert_eq!(reply.header().attributes(), 0x4321);
                assert_eq!(reply.header().instance(), 0xaabbccdd);
                assert_eq!(reply.expose_seed().is_some(), has_seed);
                if has_seed {
                    assert!(reply.expose_seed().unwrap() == &[8, 7, 6, 5, 4, 3, 2, 1]);
                }
            }
        }
    }
    let bad = frame(0xe004, 0xf001, &[0; 12], &[(0x112e, &[2])]);
    reject(
        handshake::decode_seed_exchange(
            raw(bad),
            Service::Database,
            CORRELATION,
            WireLimits::default(),
        ),
        ErrorKind::InvalidField,
    );
}

fn known(kind: usize) -> Vec<(u16, Vec<u8>)> {
    match kind {
        0 => vec![
            (0x1101, vec![0; 4]),
            (0x1102, vec![0; 2]),
            (0x1103, vec![0; 8]),
            (0x1119, vec![0]),
            (0x112e, vec![0]),
            (0x111f, vec![0; 4]),
        ],
        1 => vec![(0x112e, vec![0])],
        2 => vec![
            (0x1114, vec![0; 4]),
            (0x1104, vec![0; 4]),
            (0x1106, vec![0; 7]),
            (0x1107, vec![0; 7]),
            (0x1108, vec![0; 7]),
            (0x112c, vec![0; 4]),
            (0x111f, vec![0; 4]),
        ],
        3 => vec![(0x1104, vec![0; 4]), (0x111f, vec![0; 4])],
        _ => unreachable!(),
    }
}
#[test]
fn every_known_singleton_rejects_duplicates_and_invalid_width_in_its_own_scope() {
    for kind in 0..4 {
        for (cp, value) in known(kind) {
            assert!(
                decode(
                    kind,
                    synthetic(kind, &[(cp, &value)]),
                    WireLimits::default()
                )
                .is_ok()
            );
            reject(
                decode(
                    kind,
                    synthetic(kind, &[(cp, &value), (cp, &value)]),
                    WireLimits::default(),
                ),
                ErrorKind::DuplicateParameter,
            );
            let short = &value[..value.len() - 1];
            reject(
                decode(kind, synthetic(kind, &[(cp, short)]), WireLimits::default()),
                ErrorKind::InvalidField,
            );
            if !matches!(cp, 0x1104 | 0x111f | 0x1106 | 0x1107 | 0x1108) {
                let mut long = value;
                long.push(0);
                reject(
                    decode(kind, synthetic(kind, &[(cp, &long)]), WireLimits::default()),
                    ErrorKind::InvalidField,
                );
            }
        }
    }
    let too_long_user = vec![0; 15];
    for kind in [2, 3] {
        reject(
            decode(
                kind,
                synthetic(kind, &[(0x1104, &too_long_user)]),
                WireLimits::default(),
            ),
            ErrorKind::InvalidField,
        );
    }
}

#[test]
fn signon_and_start_borrow_raw_identifiers_dates_and_warning_without_normalization() {
    let user = [0, 0, 4, 176, 0xff, 0, 32];
    let job = [0, 0, 0, 37, 193, 64, 0, 255];
    let date = [255, 255, 255, 0, 60, 255, 255];
    let data = frame(
        0xe009,
        0xf004,
        &[0; 4],
        &[
            (0x1104, &user),
            (0x111f, &job),
            (0x1114, &[0; 4]),
            (0x1106, &date),
            (0x1107, &[0; 7]),
            (0x1108, &date),
            (0x112c, &(-23i32).to_be_bytes()),
        ],
    );
    let pointer = data.as_ptr();
    let reply = handshake::decode_signon(raw(data), CORRELATION, WireLimits::default()).unwrap();
    let raw_user = reply.user().unwrap();
    assert_eq!(raw_user.ccsid(), 1200);
    assert!(raw_user.expose() == [255, 0, 32]);
    assert!(std::ptr::eq(
        raw_user.expose().as_ptr(),
        pointer.wrapping_add(34)
    ));
    assert_eq!(reply.server_ccsid(), Some(0));
    assert_eq!(reply.warning(), Some(-23));
    let raw_job = reply.job().unwrap();
    assert_eq!(raw_job.ccsid(), 37);
    assert!(raw_job.expose() == [193, 64, 0, 255]);
    let date = reply.date_1106().unwrap();
    assert_eq!(
        (
            date.year(),
            date.month(),
            date.day(),
            date.hour(),
            date.minute(),
            date.second()
        ),
        (65535, 255, 0, 60, 255, 255)
    );
    assert_eq!(reply.date_1107().unwrap().year(), 0);
    assert_eq!(reply.date_1108().unwrap().second(), 255);
    let start = handshake::decode_start_service(
        raw(frame(
            0xe008,
            0xf002,
            &9u32.to_be_bytes(),
            &[(0x1104, &user), (0x111f, &job)],
        )),
        Service::Command,
        CORRELATION,
        WireLimits::default(),
    )
    .unwrap();
    assert_eq!(start.status(), ReplyStatus::HostFailure(9));
    assert!(start.user().unwrap().expose() == [255, 0, 32]);
    assert_eq!(start.job().unwrap().ccsid(), 37);
}

fn message(type_bytes: &[u8], text: &[u8]) -> Vec<u8> {
    let mut data = vec![0, 0, 4, 184, 0, 0, 0, 37, 0, 40];
    for field in [
        type_bytes,
        b"ID_CANARY".as_slice(),
        b"FILE  ",
        b"LIB  ",
        text,
        b"A\0B",
        b"HELP_CANARY",
    ] {
        data.extend_from_slice(&(field.len() as u32).to_be_bytes());
        data.extend_from_slice(field);
    }
    data
}
fn diagnostic_frame(count: Option<u16>, messages: &[Vec<u8>]) -> Vec<u8> {
    let count_bytes = count.map(u16::to_be_bytes);
    let mut params = Vec::new();
    if let Some(bytes) = count_bytes.as_ref() {
        params.push((0x112a, bytes.as_slice()));
    }
    params.extend(messages.iter().map(|data| (0x112b, data.as_slice())));
    frame(0xe009, 0xf004, &1u32.to_be_bytes(), &params)
}

#[test]
fn diagnostics_keep_all_seven_raw_fields_and_ccsids_in_the_original_allocation() {
    let message = message(&[0xf1, 0xf2], b"TEXT_CANARY");
    let data = diagnostic_frame(Some(1), &[message]);
    let pointer = data.as_ptr();
    let text_offset = data.windows(11).position(|w| w == b"TEXT_CANARY").unwrap();
    let reply = handshake::decode_signon(raw(data), CORRELATION, WireLimits::default()).unwrap();
    assert_eq!((reply.parameter_count(), reply.diagnostic_count()), (2, 1));
    let mut messages = reply.diagnostics();
    assert_eq!(messages.len(), 1);
    let item = messages.next().unwrap();
    assert_eq!(
        (
            item.text_ccsid(),
            item.substitution_ccsid(),
            item.severity()
        ),
        (1208, 37, 40)
    );
    assert!(item.expose_type() == [0xf1, 0xf2]);
    assert!(item.expose_id() == b"ID_CANARY");
    assert!(item.expose_file() == b"FILE  ");
    assert!(item.expose_library() == b"LIB  ");
    assert!(item.expose_text() == b"TEXT_CANARY");
    assert!(item.expose_substitution() == b"A\0B");
    assert!(item.expose_help() == b"HELP_CANARY");
    assert!(std::ptr::eq(
        item.expose_text().as_ptr(),
        pointer.wrapping_add(text_offset)
    ));
    assert!(messages.next().is_none() && messages.next().is_none());
}

#[test]
fn diagnostic_count_has_exact_zero_missing_duplicate_mismatch_and_limit_boundaries() {
    let msg = message(b"AB", b"text");
    for count in [None, Some(0)] {
        let reply = handshake::decode_signon(
            raw(diagnostic_frame(count, &[])),
            CORRELATION,
            WireLimits::new(1024, 4, 0).unwrap(),
        )
        .unwrap();
        assert_eq!(reply.diagnostic_count(), 0);
    }
    reject(
        handshake::decode_signon(
            raw(diagnostic_frame(None, std::slice::from_ref(&msg))),
            CORRELATION,
            WireLimits::default(),
        ),
        ErrorKind::MissingParameter,
    );
    for declared in [0, 2] {
        reject(
            handshake::decode_signon(
                raw(diagnostic_frame(Some(declared), std::slice::from_ref(&msg))),
                CORRELATION,
                WireLimits::default(),
            ),
            ErrorKind::InvalidDiagnostic,
        );
    }
    let twice = diagnostic_frame(Some(2), &[msg.clone(), msg.clone()]);
    let exact = WireLimits::new(twice.len(), 3, 2).unwrap();
    assert_eq!(
        handshake::decode_signon(raw(twice.clone()), CORRELATION, exact)
            .unwrap()
            .diagnostic_count(),
        2
    );
    reject(
        handshake::decode_signon(
            raw(twice.clone()),
            CORRELATION,
            WireLimits::new(twice.len(), 3, 1).unwrap(),
        ),
        ErrorKind::DiagnosticLimit,
    );
    reject(
        handshake::decode_signon(
            raw(twice.clone()),
            CORRELATION,
            WireLimits::new(twice.len(), 2, 2).unwrap(),
        ),
        ErrorKind::ParameterLimit,
    );
    reject(
        handshake::decode_signon(
            raw(twice),
            CORRELATION,
            WireLimits::new(1024, 3, 0).unwrap(),
        ),
        ErrorKind::DiagnosticLimit,
    );
    let duplicate = frame(
        0xe009,
        0xf004,
        &[0; 4],
        &[(0x112a, &[0, 0]), (0x112a, &[0, 0])],
    );
    reject(
        handshake::decode_signon(raw(duplicate), CORRELATION, WireLimits::default()),
        ErrorKind::DuplicateParameter,
    );
    let short = frame(0xe009, 0xf004, &[0; 4], &[(0x112a, &[0])]);
    reject(
        handshake::decode_signon(raw(short), CORRELATION, WireLimits::default()),
        ErrorKind::InvalidDiagnostic,
    );
    let many = vec![msg; 64];
    let data = diagnostic_frame(Some(64), &many);
    assert_eq!(
        handshake::decode_signon(raw(data), CORRELATION, WireLimits::default())
            .unwrap()
            .diagnostic_count(),
        64
    );
    let data = diagnostic_frame(Some(65), &[]);
    reject(
        handshake::decode_signon(raw(data), CORRELATION, WireLimits::default()),
        ErrorKind::DiagnosticLimit,
    );
}

#[test]
fn every_diagnostic_cut_field_overflow_type_width_and_trailing_byte_is_rejected() {
    let valid = message(b"AB", b"text");
    for cut in 0..valid.len() {
        reject(
            handshake::decode_signon(
                raw(diagnostic_frame(Some(1), &[valid[..cut].to_vec()])),
                CORRELATION,
                WireLimits::default(),
            ),
            ErrorKind::InvalidDiagnostic,
        );
    }
    let mut offset = 10;
    for _ in 0..7 {
        let length = u32::from_be_bytes(valid[offset..offset + 4].try_into().unwrap()) as usize;
        let mut corrupt = valid.clone();
        corrupt[offset..offset + 4].copy_from_slice(&u32::MAX.to_be_bytes());
        reject(
            handshake::decode_signon(
                raw(diagnostic_frame(Some(1), &[corrupt])),
                CORRELATION,
                WireLimits::default(),
            ),
            ErrorKind::InvalidDiagnostic,
        );
        offset += 4 + length;
    }
    for ty in [b"".as_slice(), b"A", b"ABC"] {
        reject(
            handshake::decode_signon(
                raw(diagnostic_frame(Some(1), &[message(ty, b"text")])),
                CORRELATION,
                WireLimits::default(),
            ),
            ErrorKind::InvalidDiagnostic,
        );
    }
    let mut trailing = valid;
    trailing.push(0);
    reject(
        handshake::decode_signon(
            raw(diagnostic_frame(Some(1), &[trailing])),
            CORRELATION,
            WireLimits::default(),
        ),
        ErrorKind::InvalidDiagnostic,
    );
}

#[test]
fn unknown_entries_and_every_implicit_format_keep_payload_and_identifiers_private() {
    let diag = message(b"??", b"TEXT_CANARY");
    let date = [7, 232, 12, 31, 23, 59, 59];
    let data = frame(
        0xe009,
        0xf004,
        &[0; 4],
        &[
            (0x7777, b"UNKNOWN_CANARY"),
            (0x1101, b"ALIEN_CANARY"),
            (0x7777, b"SECOND_CANARY"),
            (0x1104, &[0, 0, 0, 37, 193]),
            (0x1106, &date),
            (0x112a, &[0, 1]),
            (0x112b, &diag),
        ],
    );
    let reply = handshake::decode_signon(raw(data), CORRELATION, WireLimits::default()).unwrap();
    let unknown: Vec<_> = reply.unknown_parameters().collect();
    assert_eq!(
        unknown.iter().map(|p| p.code_point()).collect::<Vec<_>>(),
        [0x7777, 0x1101, 0x7777]
    );
    assert!(
        unknown[0].expose_data() == b"UNKNOWN_CANARY"
            && unknown[1].expose_data() == b"ALIEN_CANARY"
            && unknown[2].expose_data() == b"SECOND_CANARY"
    );
    let user = reply.user().unwrap();
    let date = reply.date_1106().unwrap();
    let diagnostic = reply.diagnostics().next().unwrap();
    // Numeric byte formatting can hide every text sentinel while still leaking the entire body.
    for (printed, expected) in [
        (format!("{reply:?}"), "SignonReply { redacted }"),
        (format!("{reply}"), "SignonReply { redacted }"),
        (format!("{user:?}"), "EncodedText { redacted }"),
        (format!("{user}"), "EncodedText { redacted }"),
        (format!("{date:?}"), "RawDate { redacted }"),
        (format!("{date}"), "RawDate { redacted }"),
        (format!("{diagnostic:?}"), "Diagnostic { redacted }"),
        (format!("{diagnostic}"), "Diagnostic { redacted }"),
        (
            format!("{:?}", reply.diagnostics()),
            "Diagnostics { remaining: 1 }",
        ),
        (
            format!("{:?}", reply.unknown_parameters()),
            "UnknownParameters { redacted }",
        ),
        (
            format!("{:?}", unknown[0]),
            "Parameter { code_point: 30583, data_bytes: 14 }",
        ),
    ] {
        assert_eq!(printed, expected);
    }
    let attrs =
        handshake::decode_attributes(raw(attributes(&[])), CORRELATION, WireLimits::default())
            .unwrap();
    assert_eq!(format!("{attrs:?}"), "AttributesReply { redacted }");
    assert_eq!(format!("{attrs}"), "AttributesReply { redacted }");
    assert_eq!(format!("{attrs}"), "AttributesReply { redacted }");
    let seed = handshake::decode_seed_exchange(
        raw(normal(1)),
        Service::Database,
        CORRELATION,
        WireLimits::default(),
    )
    .unwrap();
    assert_eq!(format!("{seed:?}"), "SeedExchangeReply { redacted }");
    assert_eq!(format!("{seed}"), "SeedExchangeReply { redacted }");
    assert_eq!(format!("{seed}"), "SeedExchangeReply { redacted }");
    let start = handshake::decode_start_service(
        raw(normal(3)),
        Service::Command,
        CORRELATION,
        WireLimits::default(),
    )
    .unwrap();
    assert_eq!(format!("{start:?}"), "StartServiceReply { redacted }");
    assert_eq!(format!("{start}"), "StartServiceReply { redacted }");
    assert_eq!(format!("{start}"), "StartServiceReply { redacted }");
}

#[test]
fn observed_diagnostic_regions_preserve_raw_padding_unknown_cp_and_all_four_messages() {
    let rows: Value = serde_json::from_str(include_str!("data/acs-diagnostics.json")).unwrap();
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let mut messages = 0;
    for (index, row) in rows.iter().enumerate() {
        let region: Vec<_> = row["parameter_region"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
            .collect();
        let mut data = frame(0xe009, 0xf004, &[0; 4], &[]);
        data.extend_from_slice(&region);
        let length = data.len() as u32;
        data[..4].copy_from_slice(&length.to_be_bytes());
        let reply =
            handshake::decode_signon(raw(data), CORRELATION, WireLimits::default()).unwrap();
        assert_eq!((reply.parameter_count(), reply.diagnostic_count()), (4, 2));
        assert_eq!(row["source_list_count"].as_u64(), Some(2));
        let unknown: Vec<_> = reply.unknown_parameters().collect();
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].code_point(), 0x7777);
        assert!(unknown[0].expose_data() == [9, 8, 7]);
        for (message, expected) in reply.diagnostics().zip(row["messages"].as_array().unwrap()) {
            let ccsid = u32::try_from(row["ccsid"].as_u64().unwrap()).unwrap();
            assert_eq!(
                (message.text_ccsid(), message.substitution_ccsid()),
                (ccsid, ccsid)
            );
            assert_eq!(
                u64::from(message.severity()),
                expected["source"]["severity"].as_u64().unwrap()
            );
            let actual = [
                message.expose_type(),
                message.expose_id(),
                message.expose_file(),
                message.expose_library(),
                message.expose_text(),
                message.expose_substitution(),
                message.expose_help(),
            ];
            for (field, expected) in actual
                .into_iter()
                .zip(expected["raw_fields"].as_array().unwrap())
            {
                let expected: Vec<_> = expected
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
                    .collect();
                assert!(field == expected, "region={index}");
            }
            messages += 1;
        }
    }
    assert_eq!(messages, 4);
}

/// Source supplies 33 independent width outcomes; tail bytes remain raw and are never interpreted as a calendar field.
#[test]
fn source_date_widths_preserve_full_borrowed_payload_and_redact_all_components() {
    let observations: Value =
        serde_json::from_str(include_str!("data/signon_date_widths.json")).unwrap();
    let rows = observations["facts"].as_array().unwrap();
    assert_eq!(rows.len(), 33);
    let (mut accepted, mut rejected) = (0, 0);
    for row in rows {
        let cp = u16::try_from(row["code_point"].as_u64().unwrap()).unwrap();
        let payload: Vec<u8> = row["synthetic_payload"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
            .collect();
        assert_eq!(
            payload.len(),
            usize::try_from(row["data_length"].as_u64().unwrap()).unwrap()
        );
        let bytes = frame(0xe009, 0xf004, &[0; 4], &[(cp, payload.as_slice())]);
        let pointer = bytes.as_ptr();
        let result = handshake::decode_signon(raw(bytes), CORRELATION, WireLimits::default());
        if !row["source_accepts"].as_bool().unwrap() {
            reject(result, ErrorKind::InvalidField);
            rejected += 1;
            continue;
        }
        assert_eq!(row["prefix_components_match"].as_bool(), Some(true));
        let reply = result.unwrap();
        let date = match cp {
            0x1106 => reply.date_1106(),
            0x1107 => reply.date_1107(),
            0x1108 => reply.date_1108(),
            _ => panic!("unknown date fixture CP"),
        }
        .unwrap();
        assert_eq!(
            (
                date.year(),
                date.month(),
                date.day(),
                date.hour(),
                date.minute(),
                date.second()
            ),
            (2024, 12, 31, 23, 59, 58)
        );
        assert!(date.expose() == payload.as_slice());
        // Header20 + RC4 + LL/CP6: expose borrows the original allocation rather than copying or dropping tail bytes.
        assert!(std::ptr::eq(
            date.expose().as_ptr(),
            pointer.wrapping_add(30)
        ));
        assert_eq!(format!("{date:?}"), "RawDate { redacted }");
        assert_eq!(format!("{date}"), "RawDate { redacted }");
        assert_eq!(format!("{reply:?}"), "SignonReply { redacted }");
        accepted += 1;
    }
    assert_eq!((accepted, rejected), (12, 21));
}
