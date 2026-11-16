use ts5250_hostserver::{
    program::{
        HostCapabilities,
        error::ErrorKind,
        limits::{Budget, ProgramLimits, Resource},
        messages::MessageFormat,
        wire::{Interpretation, MessageOption, ReplyPlan, decode_call, prepare_command},
    },
    secret::SecretBytes,
};
/// Use the actual command request producer so successful command counts are interpreted as diagnostics.
fn plan() -> ReplyPlan {
    prepare_command(
        String::new(),
        HostCapabilities {
            version: 0x70500,
            data_stream_level: 11,
            job_ccsid: 37,
        },
        MessageOption::All,
        &mut budget(),
    )
    .unwrap()
    .into_parts()
    .0
}
/// Start a reply budget independently of request allocation.
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
/// Independent fixed numeric terminal envelope, not production request/reply code reuse.
fn frame(count: u16, records: &[u8]) -> Vec<u8> {
    let mut raw = vec![0; 24];
    raw[6..8].copy_from_slice(&0xE008u16.to_be_bytes());
    raw[12..16].copy_from_slice(&9u32.to_be_bytes());
    raw[16..18].copy_from_slice(&4u16.to_be_bytes());
    raw[18..20].copy_from_slice(&0x8002u16.to_be_bytes());
    raw[20..22].copy_from_slice(&1u16.to_be_bytes());
    raw[22..24].copy_from_slice(&count.to_be_bytes());
    raw.extend_from_slice(records);
    let n = raw.len() as u32;
    raw[..4].copy_from_slice(&n.to_be_bytes());
    raw
}
/// Encode synthetic field lengths explicitly, including fields not interpreted by ACS.
fn record(cp: u16, fields: &[Vec<u8>]) -> Vec<u8> {
    let mut r = vec![0; 6];
    r[4..6].copy_from_slice(&cp.to_be_bytes());
    if cp == 0x1106 {
        r.extend_from_slice(&1208u32.to_be_bytes());
        r.extend_from_slice(&37u32.to_be_bytes());
        r.extend_from_slice(&20u16.to_be_bytes());
    }
    for field in fields {
        r.extend_from_slice(&(field.len() as u32).to_be_bytes());
        r.extend_from_slice(field);
    }
    let n = r.len() as u32;
    r[..4].copy_from_slice(&n.to_be_bytes());
    r
}
/// Seven raw fields retain padding and embedded NUL, with no implicit trim or decode.
fn fields7() -> Vec<Vec<u8>> {
    vec![
        vec![0xF0, 0xF2],
        b"ID00001".to_vec(),
        b"FILE      ".to_vec(),
        b"LIB       ".to_vec(),
        b"SYNTHETIC_CANARY\0".to_vec(),
        vec![0, 1, 255],
        b"HELP".to_vec(),
    ]
}
/// Build all twenty-six independent envelope positions, including opaque job/date/type/status bytes.
fn fields26() -> Vec<Vec<u8>> {
    let mut f = (0..26).map(|i| vec![i as u8]).collect::<Vec<_>>();
    f[0] = 20u32.to_be_bytes().to_vec();
    f[2] = vec![0xF0, 0xF2];
    f[3] = vec![1, 2, 3, 4];
    f[7] = b"JOB_CANARY".to_vec();
    f[8] = b"USER_CANARY".to_vec();
    f[18] = 0u32.to_be_bytes().to_vec();
    f[19] = 1u32.to_be_bytes().to_vec();
    f[21] = 1208u32.to_be_bytes().to_vec();
    f[22] = 37u32.to_be_bytes().to_vec();
    f[24] = b"TEXT_CANARY".to_vec();
    f
}

#[test]
fn fields7_raw_regions_ccsids_padding_and_borrow_owner_are_preserved() {
    let fields = fields7();
    let raw = frame(1, &record(0x1106, &fields));
    let reply = decode_call(SecretBytes::new(raw.clone()), 9, &plan(), &mut budget()).unwrap();
    let mut messages = reply.messages();
    let m = messages.next().unwrap();
    assert_eq!(messages.len(), 0);
    assert_eq!(m.format(), MessageFormat::Fields7);
    assert_eq!(m.severity(), Some(20));
    assert_eq!(m.text_ccsid(), Some(1208));
    assert_eq!(m.substitution_ccsid(), Some(37));
    assert_eq!(m.field_count(), 7);
    for (i, field) in fields.iter().enumerate() {
        assert!(m.expose_field(i).unwrap() == field);
        let p = m.expose_field(i).unwrap().as_ptr() as usize;
        let start = reply.expose_raw().as_ptr() as usize;
        assert!(p >= start && p + field.len() <= start + reply.expose_raw().len());
    }
    assert!(m.expose_field(7).is_none());
    assert!(m.expose_tail().is_empty());
    assert!(!format!("{m:?} {m} {messages:?}").contains("SYNTHETIC_CANARY"));
    assert!(reply.expose_raw() == raw);
}

#[test]
fn fields26_keep_every_position_and_per_message_limit_is_not_a_call_total() {
    let fields = fields26();
    let one = record(0x1107, &fields);
    let mut records = Vec::new();
    for _ in 0..3 {
        records.extend_from_slice(&one);
    }
    let reply = decode_call(
        SecretBytes::new(frame(3, &records)),
        9,
        &plan(),
        &mut budget(),
    )
    .unwrap();
    assert_eq!(reply.messages().len(), 3);
    assert_eq!(reply.interpretation(), Interpretation::Supported);
    for m in reply.messages() {
        assert_eq!(m.format(), MessageFormat::Fields26);
        assert_eq!(m.field_count(), 26);
        assert_eq!(m.severity(), Some(20));
        assert_eq!(m.text_ccsid(), Some(1208));
        assert_eq!(m.substitution_ccsid(), Some(37));
        for (i, field) in fields.iter().enumerate() {
            assert!(m.expose_field(i).unwrap() == field, "field {i}");
        }
        assert!(!format!("{m:?} {m}").contains("CANARY"));
    }
    let mut b = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::MessageFields, 26)
            .unwrap()
            .with_limit(Resource::Messages, 3)
            .unwrap(),
    );
    assert!(decode_call(SecretBytes::new(frame(3, &records)), 9, &plan(), &mut b).is_ok());
    for (resource, limit) in [(Resource::MessageFields, 25), (Resource::Messages, 2)] {
        let mut b = Budget::new(
            ProgramLimits::default()
                .with_limit(resource, limit)
                .unwrap(),
        );
        assert_eq!(
            decode_call(SecretBytes::new(frame(3, &records)), 9, &plan(), &mut b)
                .unwrap_err()
                .kind(),
            ErrorKind::Limit
        );
        assert_eq!(b.used(Resource::TotalBytes), 0);
    }
}

#[test]
fn every_variable_field_truncation_and_overflow_is_rejected_without_publication() {
    for (cp, fields) in [(0x1106, fields7()), (0x1107, fields26())] {
        let r = record(cp, &fields);
        for cut in 6..r.len() {
            let mut truncated = r[..cut].to_vec();
            truncated[..4].copy_from_slice(&(cut as u32).to_be_bytes());
            let mut b = budget();
            assert!(
                decode_call(SecretBytes::new(frame(1, &truncated)), 9, &plan(), &mut b).is_err(),
                "cp {cp} cut {cut}"
            );
            assert_eq!(b.used(Resource::TotalBytes), 0);
        }
        let header = if cp == 0x1106 { 16 } else { 6 };
        let mut at = header;
        for field in fields {
            let mut bad = r.clone();
            bad[at..at + 4].copy_from_slice(&u32::MAX.to_be_bytes());
            assert!(
                decode_call(SecretBytes::new(frame(1, &bad)), 9, &plan(), &mut budget()).is_err()
            );
            at += 4 + field.len();
        }
    }
}

#[test]
fn numeric_prefix_widths_are_checked_and_unknown_suffixes_are_retained() {
    for (index, width) in [(0, 4), (2, 2), (18, 4), (19, 4), (21, 4), (22, 4)] {
        let mut fields = fields26();
        fields[index].truncate(width - 1);
        assert_eq!(
            decode_call(
                SecretBytes::new(frame(1, &record(0x1107, &fields))),
                9,
                &plan(),
                &mut budget()
            )
            .unwrap_err()
            .kind(),
            ErrorKind::InvalidDiagnostic
        );
        let mut fields = fields26();
        fields[index].push(0xDD);
        let reply = decode_call(
            SecretBytes::new(frame(1, &record(0x1107, &fields))),
            9,
            &plan(),
            &mut budget(),
        )
        .unwrap();
        assert_eq!(reply.interpretation(), Interpretation::Unsupported);
        assert!(
            reply
                .messages()
                .next()
                .unwrap()
                .expose_field(index)
                .unwrap()
                == fields[index]
        );
    }
    let mut fields = fields7();
    fields[0] = vec![0xF0];
    assert!(
        decode_call(
            SecretBytes::new(frame(1, &record(0x1106, &fields))),
            9,
            &plan(),
            &mut budget()
        )
        .is_err()
    );
    let mut r = record(0x1106, &fields7());
    r.extend_from_slice(&[0xDD, 0xEE]);
    let n = r.len() as u32;
    r[..4].copy_from_slice(&n.to_be_bytes());
    let reply = decode_call(SecretBytes::new(frame(1, &r)), 9, &plan(), &mut budget()).unwrap();
    let m = reply.messages().next().unwrap();
    assert!(m.expose_tail() == [0xDD, 0xEE]);
    assert_eq!(m.interpretation(), Interpretation::Unsupported);
}

#[test]
fn unknown_messages_are_not_legacy_fallback_and_count_zero_is_explicit() {
    let unknown = [0, 0, 0, 9, 0x7F, 0x01, 1, 2, 3];
    let reply = decode_call(
        SecretBytes::new(frame(1, &unknown)),
        9,
        &plan(),
        &mut budget(),
    )
    .unwrap();
    let m = reply.messages().next().unwrap();
    assert_eq!(m.format(), MessageFormat::Unknown);
    assert_eq!(m.field_count(), 0);
    assert_eq!(m.severity(), None);
    assert!(m.expose_tail() == [1, 2, 3]);
    assert!(m.expose_record() == unknown);
    assert_eq!(reply.interpretation(), Interpretation::Unsupported);
    let mut b = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::Messages, 0)
            .unwrap(),
    );
    assert!(decode_call(SecretBytes::new(frame(0, &[])), 9, &plan(), &mut b).is_ok());
    assert!(decode_call(SecretBytes::new(frame(1, &unknown)), 9, &plan(), &mut b).is_err());
    assert!(decode_call(SecretBytes::new(frame(1, &[])), 9, &plan(), &mut budget()).is_err());
    let reply = decode_call(
        SecretBytes::new(frame(0, &unknown)),
        9,
        &plan(),
        &mut budget(),
    )
    .unwrap();
    assert_eq!(reply.messages().len(), 0);
    assert!(reply.expose_tail() == unknown);
    assert_eq!(reply.interpretation(), Interpretation::Unsupported);
    assert_eq!(
        decode_call(SecretBytes::new(frame(257, &[])), 9, &plan(), &mut budget())
            .unwrap_err()
            .kind(),
        ErrorKind::Limit
    );
}

#[test]
fn descriptor_and_raw_storage_preflight_is_exact_for_multiple_messages() {
    let r = record(0x1107, &fields26());
    let raw = frame(1, &r);
    let mut b = budget();
    let reply = decode_call(SecretBytes::new(raw.clone()), 9, &plan(), &mut b).unwrap();
    let used = b.used(Resource::TotalBytes);
    assert!(used > raw.len());
    let mut exact = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, used)
            .unwrap(),
    );
    assert!(decode_call(SecretBytes::new(raw.clone()), 9, &plan(), &mut exact).is_ok());
    let mut short = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, used - 1)
            .unwrap(),
    );
    assert!(decode_call(SecretBytes::new(raw), 9, &plan(), &mut short).is_err());
    assert_eq!(short.used(Resource::TotalBytes), 0);
    assert_eq!(reply.messages().len(), 1);
}

#[test]
fn observed_legacy_cp1106_cp1107_keep_raw_fields_and_unknown_tail() {
    let f:serde_json::Value=serde_json::from_str(include_str!("../../../.aidev/works/20261116-native-hostserver-program/01-pure-program/verification/t5-program-message-source.json")).unwrap();
    let mut count = 0;
    for row in f["observations"].as_array().unwrap() {
        let format = row["format"].as_u64().unwrap();
        count += 1;
        assert_eq!(row["source_accepted"], true);
        assert_eq!(row["known_content_equal"], true);
        let hex = row["synthetic_frame"].as_str().unwrap();
        let raw = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect::<Vec<_>>();
        let reply = decode_call(SecretBytes::new(raw.clone()), 1, &plan(), &mut budget()).unwrap();
        assert_eq!(reply.return_code(), 1024);
        let m = reply.messages().next().unwrap();
        assert_eq!(m.severity(), Some(20));
        assert!(m.expose_record() == &raw[24..]);
        if format == 0 {
            assert_eq!(m.format(), MessageFormat::Legacy);
            assert_eq!(m.text_ccsid(), None);
            assert_eq!(m.substitution_ccsid(), None);
            assert_eq!(m.field_count(), 6);
            assert!(m.expose_field(0).unwrap() == [0xF0, 0xF1]);
            assert_eq!(m.expose_field(1).unwrap().len(), 7);
            assert_eq!(m.expose_field(2).unwrap().len(), 10);
            assert_eq!(m.expose_field(3).unwrap().len(), 10);
            assert!(m.expose_field(4).unwrap() == [0xE3, 0xC5, 0xE2, 0xE3]);
            assert!(m.expose_field(5).unwrap() == [1, 2, 3]);
            if row["variant"] == 2 {
                assert!(m.expose_tail() == [99, 88]);
                assert_eq!(m.interpretation(), Interpretation::Unsupported);
            } else {
                assert!(m.expose_tail().is_empty());
                assert_eq!(m.interpretation(), Interpretation::Supported);
            }
            continue;
        }
        assert_eq!(m.text_ccsid(), Some(37));
        assert_eq!(m.substitution_ccsid(), Some(37));
        let variant = row["variant"].as_u64().unwrap();
        let short = variant == 1;
        let (id, file, lib, ty, text, sub, help) = if format == 1 {
            (1, 2, 3, 0, 4, 5, 6)
        } else {
            (1, 4, 5, 2, 24, 23, 25)
        };
        assert_eq!(m.expose_field(id).unwrap().len(), if short { 3 } else { 7 });
        assert_eq!(
            m.expose_field(file).unwrap().len(),
            if short { 2 } else { 10 }
        );
        assert_eq!(
            m.expose_field(lib).unwrap().len(),
            if short { 0 } else { 10 }
        );
        assert!(m.expose_field(ty).unwrap() == [0xF0, 0xF1]);
        assert!(m.expose_field(text).unwrap() == [0xE3, 0xC5, 0xE2, 0xE3]);
        assert!(m.expose_field(sub).unwrap() == [1, 2, 3]);
        assert!(m.expose_field(help).unwrap() == [0xC8, 0xC5, 0xD3, 0xD7]);
        if variant == 2 {
            assert!(m.expose_tail() == [99, 88]);
            assert_eq!(m.interpretation(), Interpretation::Unsupported);
        } else {
            assert!(m.expose_tail().is_empty());
            assert_eq!(m.interpretation(), Interpretation::Supported);
        }
    }
    assert_eq!(count, 8);
}

#[test]
fn legacy_lengths_are_bounded_and_opaque_diagnostic_ccsid_does_not_drive_decoding() {
    let mut r = vec![0; 45];
    r[..4].copy_from_slice(&45u32.to_be_bytes());
    r[4..6].copy_from_slice(&0x1102u16.to_be_bytes());
    r[6..13].copy_from_slice(b"ID00001");
    r[13..15].copy_from_slice(&[0xF0, 0xF1]);
    r[15..17].copy_from_slice(&20u16.to_be_bytes());
    r[37..39].copy_from_slice(&2u16.to_be_bytes());
    r[39..41].copy_from_slice(&2u16.to_be_bytes());
    r[41..].copy_from_slice(&[1, 2, 3, 4]);
    let reply = decode_call(SecretBytes::new(frame(1, &r)), 9, &plan(), &mut budget()).unwrap();
    let m = reply.messages().next().unwrap();
    assert!(m.expose_field(5).unwrap() == [1, 2]);
    assert!(m.expose_field(4).unwrap() == [3, 4]);
    for cut in 6..45 {
        let mut bad = r[..cut].to_vec();
        bad[..4].copy_from_slice(&(cut as u32).to_be_bytes());
        assert!(decode_call(SecretBytes::new(frame(1, &bad)), 9, &plan(), &mut budget()).is_err());
    }
    let mut bad = r.clone();
    bad[37..39].copy_from_slice(&u16::MAX.to_be_bytes());
    assert!(decode_call(SecretBytes::new(frame(1, &bad)), 9, &plan(), &mut budget()).is_err());
    let mut low = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::MessageFields, 5)
            .unwrap(),
    );
    assert_eq!(
        decode_call(SecretBytes::new(frame(1, &r)), 9, &plan(), &mut low)
            .unwrap_err()
            .kind(),
        ErrorKind::Limit
    );
    let mut unknown = r;
    unknown[4..6].copy_from_slice(&0x1108u16.to_be_bytes());
    let reply = decode_call(
        SecretBytes::new(frame(1, &unknown)),
        9,
        &plan(),
        &mut budget(),
    )
    .unwrap();
    assert_eq!(
        reply.messages().next().unwrap().format(),
        MessageFormat::Unknown
    );
    let mut r = record(0x1106, &fields7());
    r[6..10].copy_from_slice(&65535u32.to_be_bytes());
    r[10..14].copy_from_slice(&65535u32.to_be_bytes());
    let reply = decode_call(SecretBytes::new(frame(1, &r)), 9, &plan(), &mut budget()).unwrap();
    let m = reply.messages().next().unwrap();
    assert_eq!(m.text_ccsid(), Some(65535));
    assert_eq!(m.substitution_ccsid(), Some(65535));
    assert_eq!(m.interpretation(), Interpretation::Supported);
    assert!(m.expose_field(4).unwrap() == b"SYNTHETIC_CANARY\0");
}
