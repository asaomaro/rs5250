use serde_json::Value as Json;
use ts5250_hostserver::{
    program::{
        HostCapabilities, Parameter,
        error::ErrorKind,
        limits::{Budget, ProgramLimits, Resource},
        names::{Library, ObjectName, ProgramName, QualifiedObject},
        values::{Value, ValueType},
        wire::{
            AttributeStatus, Interpretation, MessageOption, ReplyPlan, decode_attributes,
            decode_call, prepare_command, prepare_program,
        },
    },
    secret::SecretBytes,
};
/// Construct independent numeric envelopes rather than using the request emitter as an oracle.
fn terminal(id: u16, rc: u16, count: u16, records: &[u8]) -> Vec<u8> {
    let mut raw = vec![0; 24];
    raw[6..8].copy_from_slice(&0xE008u16.to_be_bytes());
    raw[12..16].copy_from_slice(&7u32.to_be_bytes());
    raw[16..18].copy_from_slice(&4u16.to_be_bytes());
    raw[18..20].copy_from_slice(&id.to_be_bytes());
    raw[20..22].copy_from_slice(&rc.to_be_bytes());
    raw[22..24].copy_from_slice(&count.to_be_bytes());
    raw.extend_from_slice(records);
    let len = raw.len() as u32;
    raw[..4].copy_from_slice(&len.to_be_bytes());
    raw
}
/// Encode only the public synthetic LL/CP/declaration/usage contract.
fn record(declared: u32, usage: u16, body: &[u8]) -> Vec<u8> {
    let mut r = Vec::new();
    r.extend_from_slice(&((12 + body.len()) as u32).to_be_bytes());
    r.extend_from_slice(&0x1103u16.to_be_bytes());
    r.extend_from_slice(&declared.to_be_bytes());
    r.extend_from_slice(&usage.to_be_bytes());
    r.extend_from_slice(body);
    r
}
/// Give decoder mapping from an actual request, preserving the producer/consumer contract.
fn plan(outputs: &[usize]) -> ReplyPlan {
    let n = ProgramName::new(QualifiedObject::new(
        Library::Current,
        ObjectName::new("PGM").unwrap(),
    ));
    let p = outputs
        .iter()
        .map(|&n| Parameter::output(n).unwrap())
        .collect();
    let (plan, _) = prepare_program(
        n,
        p,
        HostCapabilities {
            version: 0x70500,
            data_stream_level: 6,
            job_ccsid: 37,
        },
        MessageOption::All,
        &mut budget(),
    )
    .unwrap()
    .into_parts();
    plan
}
/// Command counts are diagnostics even when the host returns RC zero.
fn command_plan() -> ReplyPlan {
    prepare_command(
        String::new(),
        HostCapabilities {
            version: 0x70500,
            data_stream_level: 6,
            job_ccsid: 37,
        },
        MessageOption::All,
        &mut budget(),
    )
    .unwrap()
    .into_parts()
    .0
}
/// Decoder-owned assets use their own reply budget, separate from request preparation.
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
/// Parse only synthetic fixture bytes without printing their contents on assertion failure.
fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn observed_24_reply_conditions_keep_actual_declaration_and_request_distinct() {
    let f: Json = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261116-native-hostserver-program/research/program-reply-facts.json"
    ))
    .unwrap();
    let p = plan(&[15]);
    for (i, row) in f["observations"].as_array().unwrap().iter().enumerate() {
        let usage = row["usage"].as_u64().unwrap() as u16;
        let declared = row["declared"].as_u64().unwrap() as u32;
        let body = if usage >= 22 {
            vec![27, 1, 2, 0, 5]
        } else {
            vec![1, 2]
        };
        let raw = terminal(0x8003, 0, 1, &record(declared, usage, &body));
        let result = decode_call(SecretBytes::new(raw), 7, &p, &mut budget());
        if row["accepted"] == true {
            let reply = result.unwrap();
            let output = reply.output(0).unwrap();
            assert_eq!(output.requested_capacity(), 15);
            assert_eq!(output.declared_len(), Some(declared as usize));
            assert_eq!(
                output.actual_len(),
                Some(row["output_length"].as_u64().unwrap() as usize)
            );
            let expected = hex(row["synthetic_output"].as_str().unwrap());
            let mut out = vec![0xAA; expected.len() + 1];
            assert_eq!(output.copy_into(&mut out).unwrap(), expected.len());
            assert!(out[..expected.len()] == expected, "reply row {i}");
            assert_eq!(out[expected.len()], 0xAA);
        } else {
            assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidRecord);
        }
    }
}

#[test]
fn header_correlation_family_template_length_all_cuts_and_trailing_frame_are_checked() {
    let p = plan(&[2]);
    let valid = terminal(0x8003, 0, 1, &record(2, 12, &[1, 2]));
    for cut in 0..valid.len() {
        assert!(
            decode_call(
                SecretBytes::new(valid[..cut].to_vec()),
                7,
                &p,
                &mut budget()
            )
            .is_err(),
            "cut {cut}"
        );
    }
    for (offset, bytes) in [
        (6, &[0xE0, 0x09][..]),
        (12, &[0, 0, 0, 8][..]),
        (18, &[0x80, 0x02][..]),
    ] {
        let mut bad = valid.clone();
        bad[offset..offset + bytes.len()].copy_from_slice(bytes);
        assert_eq!(
            decode_call(SecretBytes::new(bad), 7, &p, &mut budget())
                .unwrap_err()
                .kind(),
            ErrorKind::UnexpectedReply
        );
    }
    let mut bad = valid.clone();
    bad[16..18].copy_from_slice(&5u16.to_be_bytes());
    assert!(decode_call(SecretBytes::new(bad), 7, &p, &mut budget()).is_err());
    let mut bad = valid.clone();
    bad.push(0);
    assert!(decode_call(SecretBytes::new(bad), 7, &p, &mut budget()).is_err());
    assert!(decode_call(SecretBytes::new(valid), 7, &command_plan(), &mut budget()).is_err());
}

#[test]
fn successful_output_count_mapping_is_exact_and_failure_counts_are_messages() {
    let p = plan(&[2, 4]);
    let mut records = record(2, 12, &[1, 2]);
    records.extend_from_slice(&record(4, 13, &[3]));
    let reply = decode_call(
        SecretBytes::new(terminal(0x8003, 0, 2, &records)),
        7,
        &p,
        &mut budget(),
    )
    .unwrap();
    assert_eq!(reply.output_count(), 2);
    assert_eq!(reply.output(1).unwrap().argument_index(), 1);
    assert_eq!(reply.output(1).unwrap().actual_len(), Some(4));
    for count in [0, 1, 3] {
        assert!(
            decode_call(
                SecretBytes::new(terminal(0x8003, 0, count, &records)),
                7,
                &p,
                &mut budget()
            )
            .is_err()
        );
    }
    let reply = decode_call(
        SecretBytes::new(terminal(0x9003, 37, 0, &[])),
        7,
        &p,
        &mut budget(),
    )
    .unwrap();
    assert_eq!(reply.return_code(), 37);
    assert_eq!(reply.output_count(), 0);
    assert_eq!(reply.messages().len(), 0);
    assert!(
        decode_call(
            SecretBytes::new(terminal(0x9003, 0, 0, &[])),
            7,
            &plan(&[]),
            &mut budget()
        )
        .is_err()
    );
    assert!(
        decode_call(
            SecretBytes::new(terminal(0x8002, 0, 0, &[])),
            7,
            &command_plan(),
            &mut budget()
        )
        .is_ok()
    );
}

#[test]
fn unknown_cp_usage_and_tail_remain_raw_unsupported() {
    let p = plan(&[2]);
    let mut unknown = record(2, 12, &[1, 2]);
    unknown[4..6].copy_from_slice(&0x7F01u16.to_be_bytes());
    let raw = terminal(0x8003, 0, 1, &unknown);
    let reply = decode_call(SecretBytes::new(raw.clone()), 7, &p, &mut budget()).unwrap();
    assert_eq!(reply.interpretation(), Interpretation::Unsupported);
    let output = reply.output(0).unwrap();
    assert_eq!(output.actual_len(), None);
    assert_eq!(output.usage(), None);
    assert!(output.expose_record() == unknown);
    let mut out = [0xCC; 4];
    assert_eq!(
        output.copy_into(&mut out).unwrap_err().kind(),
        ErrorKind::Unsupported
    );
    assert!(out == [0xCC; 4]);
    assert!(reply.expose_raw() == raw);
    let reply = decode_call(
        SecretBytes::new(terminal(0x8003, 0, 1, &record(2, 0xFFFF, &[1, 2]))),
        7,
        &p,
        &mut budget(),
    )
    .unwrap();
    assert_eq!(reply.output(0).unwrap().usage(), Some(0xFFFF));
    assert_eq!(reply.interpretation(), Interpretation::Unsupported);
    let mut records = record(2, 12, &[1, 2]);
    records.extend_from_slice(&[0xCC, 0xDD]);
    let reply = decode_call(
        SecretBytes::new(terminal(0x8003, 0, 1, &records)),
        7,
        &p,
        &mut budget(),
    )
    .unwrap();
    assert!(reply.expose_tail() == [0xCC, 0xDD]);
    assert_eq!(reply.interpretation(), Interpretation::Unsupported);
}

#[test]
fn local_typed_capacity_and_budget_failures_keep_raw_reply_available() {
    let p = plan(&[2]);
    let raw = terminal(0x8003, 0, 1, &record(4, 12, &[0x12, 0x34]));
    let reply = decode_call(SecretBytes::new(raw.clone()), 7, &p, &mut budget()).unwrap();
    assert_eq!(
        reply
            .decode_output(0, ValueType::U16, &mut budget())
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidWidth
    );
    assert!(reply.expose_raw() == raw);
    let decoded = reply
        .decode_output(0, ValueType::U32, &mut budget())
        .unwrap();
    if let Value::U32(ref v) = decoded {
        assert_eq!(*v, 0x12340000);
    } else {
        panic!("typed output")
    }
    let mut short = [0xCC; 3];
    assert_eq!(
        reply
            .output(0)
            .unwrap()
            .copy_into(&mut short)
            .unwrap_err()
            .kind(),
        ErrorKind::OutputTooSmall
    );
    assert!(short == [0xCC; 3]);
    let mut low = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, 3)
            .unwrap(),
    );
    assert!(reply.output(0).unwrap().materialize(&mut low).is_err());
    assert!(reply.expose_raw() == raw);
}

#[test]
fn malformed_records_and_rle_are_rejected_before_retained_budget_admission() {
    let p = plan(&[4]);
    let mut low = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::Arguments, 0)
            .unwrap(),
    );
    assert_eq!(
        decode_call(
            SecretBytes::new(terminal(0x8003, 0, 1, &record(4, 12, &[]))),
            7,
            &p,
            &mut low
        )
        .unwrap_err()
        .kind(),
        ErrorKind::Limit
    );
    assert_eq!(low.used(Resource::TotalBytes), 0);
    let mut cases = vec![
        record(1, 12, &[1, 2]),
        record(4, 22, &[27]),
        record(4, 22, &[]),
    ];
    let mut bad = record(4, 12, &[]);
    bad[..4].copy_from_slice(&5u32.to_be_bytes());
    cases.push(bad);
    let mut bad = record(4, 12, &[]);
    bad[..4].copy_from_slice(&u32::MAX.to_be_bytes());
    cases.push(bad);
    for record in cases {
        let mut b = budget();
        assert!(
            decode_call(
                SecretBytes::new(terminal(0x8003, 0, 1, &record)),
                7,
                &p,
                &mut b
            )
            .is_err()
        );
        assert_eq!(b.used(Resource::TotalBytes), 0);
    }
    let mut b = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::ArgumentBytes, 3)
            .unwrap(),
    );
    assert!(
        decode_call(
            SecretBytes::new(terminal(0x8003, 0, 1, &record(4, 12, &[]))),
            7,
            &p,
            &mut b
        )
        .is_err()
    );
    assert_eq!(b.used(Resource::TotalBytes), 0);
}

#[test]
fn reply_budget_charges_raw_descriptors_and_actual_rle_once() {
    let p = plan(&[10]);
    let raw = terminal(0x8003, 0, 1, &record(0, 22, &[27, 1, 2, 0, 5]));
    let mut measured = budget();
    let measured_raw = raw.clone();
    let measured_capacity = measured_raw.capacity();
    let reply = decode_call(SecretBytes::new(measured_raw), 7, &p, &mut measured).unwrap();
    let used = measured.used(Resource::TotalBytes);
    assert!(used > measured_capacity + 10);
    assert_eq!(reply.output(0).unwrap().actual_len(), Some(10));
    let plain_raw = terminal(0x8003, 0, 1, &record(10, 12, &[1, 2].repeat(5)));
    let mut plain_budget = budget();
    let plain_owned = plain_raw.clone();
    let plain_capacity = plain_owned.capacity();
    assert!(decode_call(SecretBytes::new(plain_owned), 7, &p, &mut plain_budget).is_ok());
    assert_eq!(
        used - measured_capacity,
        plain_budget.used(Resource::TotalBytes) - plain_capacity + 10
    );
    let exact = ProgramLimits::default()
        .with_limit(Resource::TotalBytes, used)
        .unwrap();
    let mut b = Budget::new(exact);
    assert!(decode_call(SecretBytes::new(raw.clone()), 7, &p, &mut b).is_ok());
    assert_eq!(b.used(Resource::TotalBytes), used);
    let mut b = Budget::new(exact.with_limit(Resource::TotalBytes, used - 1).unwrap());
    assert!(decode_call(SecretBytes::new(raw.clone()), 7, &p, &mut b).is_err());
    assert_eq!(b.used(Resource::TotalBytes), 0);
    let mut b = budget();
    b.charge(Resource::TotalBytes, 9).unwrap();
    let original_capacity = raw.capacity();
    assert!(decode_call(SecretBytes::new(raw), 7, &p, &mut b).is_ok());
    assert_eq!(
        b.used(Resource::TotalBytes),
        used - measured_capacity + original_capacity + 9
    );
}

#[test]
fn attribute_success_rejection_unknown_bytes_and_formatting_keep_ownership() {
    let mut raw = terminal(0x8001, 0, 0, &[0; 12]);
    raw[16..18].copy_from_slice(&16u16.to_be_bytes());
    raw[22..26].copy_from_slice(&37u32.to_be_bytes());
    raw[26..34].copy_from_slice(b"SENTINEL");
    raw[34..36].copy_from_slice(&11u16.to_be_bytes());
    raw.extend_from_slice(&[9, 8]);
    let len = raw.len() as u32;
    raw[..4].copy_from_slice(&len.to_be_bytes());
    let reply = decode_attributes(SecretBytes::new(raw.clone()), 7, &mut budget()).unwrap();
    assert_eq!(reply.job_ccsid(), Some(37));
    assert_eq!(reply.data_stream_level(), Some(11));
    assert_eq!(reply.capabilities(0x70500).unwrap().version, 0x70500);
    assert!(reply.expose_unknown_prefix() == b"SENTINEL");
    assert!(reply.expose_tail() == [9, 8]);
    assert!(reply.expose_raw() == raw);
    assert!(!format!("{reply:?} {reply}").contains("SENTINEL"));
    raw[20..22].copy_from_slice(&17u16.to_be_bytes());
    let refused = decode_attributes(SecretBytes::new(raw), 7, &mut budget()).unwrap();
    assert_eq!(refused.return_code(), 17);
    assert_eq!(refused.capabilities(0x70500), None);
}

#[test]
fn attribute_known_warnings_keep_usable_capabilities_and_fatal_unknown_are_distinct() {
    for (code, status) in [
        (0, AttributeStatus::Accepted),
        (256, AttributeStatus::Warning),
        (260, AttributeStatus::Warning),
        (261, AttributeStatus::Warning),
        (262, AttributeStatus::Warning),
        (263, AttributeStatus::Warning),
        (264, AttributeStatus::Warning),
        (257, AttributeStatus::Fatal),
        (258, AttributeStatus::Fatal),
        (259, AttributeStatus::Fatal),
        (17, AttributeStatus::Unsupported),
    ] {
        let mut raw = terminal(0x8001, code, 0, &[0; 12]);
        raw[16..18].copy_from_slice(&16u16.to_be_bytes());
        raw[22..26].copy_from_slice(&273u32.to_be_bytes());
        raw[34..36].copy_from_slice(&11u16.to_be_bytes());
        let reply = decode_attributes(SecretBytes::new(raw), 7, &mut budget()).unwrap();
        assert_eq!(reply.return_code(), code);
        assert_eq!(reply.status(), status);
        assert_eq!(
            reply.capabilities(0x70500).is_some(),
            matches!(status, AttributeStatus::Accepted | AttributeStatus::Warning)
        );
    }
}

#[test]
fn logical_zero_suffix_total_is_checked_without_allocating_declared_capacity() {
    let mut records = record(8 << 20, 12, &[]);
    records.extend_from_slice(&record(8 << 20, 13, &[]));
    let mut b = budget();
    let reply = decode_call(
        SecretBytes::new(terminal(0x8003, 0, 2, &records)),
        7,
        &plan(&[1, 1]),
        &mut b,
    )
    .unwrap();
    assert_eq!(reply.output(0).unwrap().actual_len(), Some(8 << 20));
    assert_eq!(reply.output(1).unwrap().actual_len(), Some(8 << 20));
    assert!(b.used(Resource::TotalBytes) < 4096);
    records.extend_from_slice(&record(1, 12, &[]));
    let mut b = budget();
    assert_eq!(
        decode_call(
            SecretBytes::new(terminal(0x8003, 0, 3, &records)),
            7,
            &plan(&[1, 1, 1]),
            &mut b
        )
        .unwrap_err()
        .kind(),
        ErrorKind::Limit
    );
    assert_eq!(b.used(Resource::TotalBytes), 0);
    let p = plan(&[1]);
    let raw = terminal(0x8003, 0, 1, &record(u32::MAX, 99, &[1]));
    let reply = decode_call(SecretBytes::new(raw), 7, &p, &mut budget()).unwrap();
    assert_eq!(
        reply.output(0).unwrap().declared_len(),
        Some(u32::MAX as usize)
    );
    assert_eq!(reply.output(0).unwrap().actual_len(), None);
    assert_eq!(reply.interpretation(), Interpretation::Unsupported);
}

#[test]
fn unknown_attribute_ccsid_retains_raw_metadata_without_ready_capabilities() {
    let mut raw = terminal(0x8001, 0, 0, &[0; 12]);
    raw[16..18].copy_from_slice(&16u16.to_be_bytes());
    raw[22..26].copy_from_slice(&65535u32.to_be_bytes());
    raw[34..36].copy_from_slice(&11u16.to_be_bytes());
    let reply = decode_attributes(SecretBytes::new(raw.clone()), 7, &mut budget()).unwrap();
    assert_eq!(reply.status(), AttributeStatus::Accepted);
    assert_eq!(reply.job_ccsid(), Some(65535));
    assert_eq!(reply.data_stream_level(), Some(11));
    assert!(!reply.conversion_supported());
    assert_eq!(reply.capabilities(0x70500), None);
    assert!(reply.expose_raw() == raw);
}
