//! Independent synthetic diagnostic bytes; ACS, Java, Node, and live hosts are not required.
use ts5250_hostserver::database::{
    cell::{RawBackingKind, RawRegion},
    diagnostic::{DiagnosticRef, DiagnosticReply, MessageKind, SqlcaShape},
    error::DatabaseErrorKind as Error,
    limits::{DatabaseLimits, LEDGER_BYTES, OperationWork, Resource, RetainedLedger, WorkBudget},
    wire::ReplyEnvelope,
};

fn context<T>(
    limits: DatabaseLimits,
    run: impl FnOnce(&RetainedLedger, &mut OperationWork<'_>) -> T,
) -> T {
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let mut work = execution.operation(&mut session).unwrap();
    run(&ledger, &mut work)
}
fn frame(parameters: &[(u16, &[u8])], class: u16, code: i32) -> Vec<u8> {
    let mut bytes = vec![0; 40];
    bytes[6..8].copy_from_slice(&[0xe0, 4]);
    bytes[16..20].copy_from_slice(&[0, 20, 0x28, 0]);
    bytes[34..36].copy_from_slice(&class.to_be_bytes());
    bytes[36..40].copy_from_slice(&code.to_be_bytes());
    for (cp, payload) in parameters {
        bytes.extend_from_slice(&((payload.len() + 6) as u32).to_be_bytes());
        bytes.extend_from_slice(&cp.to_be_bytes());
        bytes.extend_from_slice(payload);
    }
    let length = bytes.len() as u32;
    bytes[..4].copy_from_slice(&length.to_be_bytes());
    bytes
}
fn envelope(bytes: &[u8], ledger: &RetainedLedger, work: &mut OperationWork<'_>) -> ReplyEnvelope {
    let raw = RawRegion::copy(RawBackingKind::Frame, bytes, ledger, work).unwrap();
    ReplyEnvelope::parse(&raw, work).unwrap()
}
fn full() -> Vec<u8> {
    let mut bytes = vec![0; 138];
    bytes[..8].copy_from_slice(b"opaque!?");
    bytes[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
    bytes[12..16].copy_from_slice(&(-204i32).to_be_bytes());
    bytes[16..18].copy_from_slice(&2i16.to_be_bytes());
    bytes[18..20].copy_from_slice(&[0xe7, 0x40]);
    bytes[88..96].copy_from_slice(&[0xa6; 8]);
    for (index, value) in [i32::MIN, -1, 0, 1, i32::MAX, -17].into_iter().enumerate() {
        bytes[96 + index * 4..100 + index * 4].copy_from_slice(&value.to_be_bytes());
    }
    bytes[120..131].copy_from_slice(&[0xa7; 11]);
    bytes[124] = 0xf2;
    bytes[131..136].copy_from_slice(&[0xf0, 0xf1, 0xf0, 0xf0, 0xf4]);
    bytes[136..].copy_from_slice(&[0xbb, 0xcc]);
    bytes
}

#[test]
fn full_sqlca_uses_payload_offsets_and_keeps_host_status_and_tail_separate() {
    context(DatabaseLimits::default(), |ledger, work| {
        let payload = full();
        let bytes = frame(&[(0x3807, &payload)], 2, 701);
        let reply = DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work).unwrap();
        assert_eq!(reply.error_class(), 2);
        assert_eq!(reply.return_code(), 701);
        let DiagnosticRef::Sqlca(ca) = reply.record(0).unwrap() else {
            panic!()
        };
        assert_eq!(ca.shape(), SqlcaShape::Full);
        assert_eq!(ca.raw(), payload);
        assert_eq!(ca.sql_code(), Some(-204));
        for (index, value) in [i32::MIN, -1, 0, 1, i32::MAX, -17].into_iter().enumerate() {
            assert_eq!(ca.errd(index), Some(value));
        }
        assert_eq!(ca.errd(6), None);
        assert_eq!(ca.errd(usize::MAX), None);
        assert_eq!(ca.declared_length_bits(), Some(u32::MAX));
        assert_eq!(ca.eyecatcher_raw(), Some(&b"opaque!?"[..]));
        assert_eq!(ca.warn5(), Some(0xf2));
        assert_eq!(ca.warnings_raw().unwrap().len(), 11);
        assert_eq!(ca.errp_raw(), Some(&[0xa6; 8][..]));
        assert_eq!(ca.errmc_length(), Some(2));
        let mut decoded = [0xa5; 6];
        assert_eq!(
            ca.errmc().unwrap().decode_into(&mut decoded, work).unwrap(),
            2
        );
        assert_eq!(&decoded, b"X \xa5\xa5\xa5\xa5");
        assert_eq!(
            ca.sql_state().unwrap().expose(),
            &[0xf0, 0xf1, 0xf0, 0xf0, 0xf4]
        );
        assert_eq!(
            ca.sql_state()
                .unwrap()
                .decode_into(&mut decoded, work)
                .unwrap(),
            5
        );
        assert_eq!(&decoded, b"01004\xa5");
        assert_eq!(ca.unknown_tail(), Some(&[0xbb, 0xcc][..]));
        assert_eq!(reply.envelope().raw().expose(), bytes);
    });
}

#[test]
fn errp_is_payload_relative_after_a_large_preceding_parameter() {
    context(DatabaseLimits::default(), |ledger, work| {
        let payload = full();
        let bytes = frame(&[(0x7ffe, &[0xa5; 181]), (0x3807, &payload)], 0, 0);
        let reply = DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work).unwrap();
        let DiagnosticRef::Sqlca(ca) = reply.record(0).unwrap() else {
            panic!()
        };
        assert_eq!(ca.shape(), SqlcaShape::Full);
        assert_eq!(ca.errp_raw(), Some(&[0xa6; 8][..]));
        assert_eq!(ca.sql_code(), Some(-204));
    });
}

#[test]
fn empty_and_every_unconfirmed_short_body_expose_no_fabricated_full_fields() {
    context(DatabaseLimits::default(), |ledger, work| {
        for length in 0..136 {
            let payload = vec![0xa5; length];
            let next = full();
            let bytes = frame(&[(0x3807, &payload), (0x3807, &next)], 0, 0);
            let reply = DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work).unwrap();
            let DiagnosticRef::Sqlca(ca) = reply.record(0).unwrap() else {
                panic!()
            };
            assert_eq!(
                ca.shape(),
                if length == 0 {
                    SqlcaShape::Empty
                } else {
                    SqlcaShape::UnsupportedShort
                }
            );
            assert_eq!(ca.raw(), payload);
            assert_eq!(ca.sql_code(), None);
            assert_eq!(ca.errd(0), None);
            assert_eq!(ca.declared_length_bits(), None);
            assert_eq!(ca.eyecatcher_raw(), None);
            assert_eq!(ca.warn5(), None);
            assert_eq!(ca.warnings_raw(), None);
            assert_eq!(ca.errp_raw(), None);
            assert_eq!(ca.errmc_length(), None);
            assert!(ca.errmc().is_none());
            assert!(ca.sql_state().is_none());
            assert_eq!(ca.unknown_tail(), None);
            assert_eq!(reply.record_count(), 2);
        }
        let bytes = frame(&[(0x3807, &[]), (0x3807, &[1; 16])], 0, 0);
        assert_eq!(
            DiagnosticReply::parse(envelope(&bytes, ledger, work), 65535, work)
                .unwrap()
                .record_count(),
            2
        );
    });
}

#[test]
fn signed_errml_span_is_checked_without_inventing_a_canonical_maximum() {
    context(DatabaseLimits::default(), |ledger, work| {
        for value in [i16::MIN, -1] {
            let mut payload = full();
            // A wrong unsigned cast would fit in this trailing storage, so bounds checks alone cannot pass the oracle.
            payload.resize(65554, 0xa5);
            payload[16..18].copy_from_slice(&value.to_be_bytes());
            let bytes = frame(&[(0x3807, &payload)], 0, 0);
            assert_eq!(
                DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
        }
        for (length, accepted) in [
            (0i16, true),
            (70, true),
            (118, true),
            (119, false),
            (i16::MAX, false),
        ] {
            let mut payload = full();
            payload.truncate(136);
            payload[16..18].copy_from_slice(&length.to_be_bytes());
            let bytes = frame(&[(0x3807, &payload)], 0, 0);
            let parsed = DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work);
            if accepted {
                let reply = parsed.unwrap();
                let DiagnosticRef::Sqlca(ca) = reply.record(0).unwrap() else {
                    panic!()
                };
                assert_eq!(ca.errmc().unwrap().expose().len(), length as usize);
            } else {
                assert_eq!(parsed.unwrap_err().kind(), Error::InvalidLength);
            }
        }
        let mut payload = full();
        payload.resize(18 + i16::MAX as usize, 0xa5);
        payload[16..18].copy_from_slice(&i16::MAX.to_be_bytes());
        let bytes = frame(&[(0x3807, &payload)], 0, 0);
        let reply = DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work).unwrap();
        let DiagnosticRef::Sqlca(ca) = reply.record(0).unwrap() else {
            panic!()
        };
        assert_eq!(ca.errmc_length(), Some(32767));
    });
}

#[test]
fn full_state_requires_explicit_strict_codec_and_exact_ascii_state_shape() {
    context(DatabaseLimits::default(), |ledger, work| {
        for state in [b"0000 ", b"abcde", b"0000\xff", b"00\0AB"] {
            let mut payload = full();
            payload[131..136].copy_from_slice(state);
            let bytes = frame(&[(0x3807, &payload)], 0, 0);
            assert_eq!(
                DiagnosticReply::parse(envelope(&bytes, ledger, work), 1208, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidValue
            );
        }
        let mut payload = full();
        payload[131..136].copy_from_slice(b"01S02");
        let bytes = frame(&[(0x3807, &payload)], 0, 0);
        let reply = DiagnosticReply::parse(envelope(&bytes, ledger, work), 1208, work).unwrap();
        let DiagnosticRef::Sqlca(ca) = reply.record(0).unwrap() else {
            panic!()
        };
        assert_eq!(ca.sql_state().unwrap().ccsid(), 1208);
        assert_eq!(
            DiagnosticReply::parse(envelope(&bytes, ledger, work), 65535, work)
                .unwrap_err()
                .kind(),
            Error::UnsupportedCcsid
        );
    });
}

#[test]
fn message_prefixes_empty_presence_and_wire_order_remain_distinct() {
    context(DatabaseLimits::default(), |ledger, work| {
        let payload = full();
        let bytes = frame(
            &[
                (0x3802, &[4, 0xb8, 0x7f, 0xfe, b' ', b'a', b' ']),
                (0x7ffe, &[9, 8, 7]),
                (0x3807, &payload),
                (0x380e, &[6, 5, 4]),
                (0x3801, &[]),
                (0x3803, &[0, 37, 0xff, 0xff, 0xc1]),
                (0x3801, &[0, 37]),
                (0x3802, &[4, 0xb8, 0, 0]),
                (0x3802, &[]),
            ],
            0xffff,
            i32::MIN,
        );
        let reply = DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work).unwrap();
        assert_eq!(reply.record_count(), 7);
        assert_eq!(reply.error_class(), 65535);
        assert_eq!(reply.return_code(), i32::MIN);
        assert_eq!(reply.envelope().parameter_count(), 9);
        assert_eq!(reply.envelope().parameter(1).unwrap().expose(), &[9, 8, 7]);
        assert_eq!(reply.envelope().parameter(3).unwrap().expose(), &[6, 5, 4]);
        let DiagnosticRef::Message(first) = reply.record(0).unwrap() else {
            panic!()
        };
        assert_eq!(first.kind(), MessageKind::FirstText);
        assert_eq!(first.prefix_opaque(), Some(&[0x7f, 0xfe][..]));
        assert_eq!(first.ccsid(), Some(1208));
        let mut out = [0xa5; 4];
        assert_eq!(
            first.text().unwrap().decode_into(&mut out, work).unwrap(),
            3
        );
        assert_eq!(&out, b" a \xa5");
        let DiagnosticRef::Message(empty) = reply.record(2).unwrap() else {
            panic!()
        };
        assert_eq!(empty.kind(), MessageKind::Id);
        assert!(!empty.has_data());
        assert!(empty.text().is_none());
        assert_eq!(empty.ccsid(), None);
        let DiagnosticRef::Message(second) = reply.record(3).unwrap() else {
            panic!()
        };
        assert_eq!(second.kind(), MessageKind::SecondText);
        assert_eq!(second.prefix_opaque(), Some(&[255, 255][..]));
        assert_eq!(
            second.text().unwrap().decode_into(&mut out, work).unwrap(),
            1
        );
        assert_eq!(out[0], b'A');
        for index in [4, 5] {
            let DiagnosticRef::Message(present) = reply.record(index).unwrap() else {
                panic!()
            };
            assert!(present.has_data());
            assert_eq!(present.text().unwrap().decoded_len(work).unwrap(), 0);
        }
        assert!(reply.record(7).is_none());
    });
}

#[test]
fn malformed_message_prefixes_reject_but_unknown_text_conversion_is_explicit() {
    context(DatabaseLimits::default(), |ledger, work| {
        for (cp, maximum) in [(0x3801, 2), (0x3802, 4), (0x3803, 4)] {
            for length in 1..maximum {
                let payload = vec![0; length];
                let bytes = frame(&[(cp, &payload)], 0, 0);
                assert_eq!(
                    DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work)
                        .unwrap_err()
                        .kind(),
                    Error::InvalidLength
                );
            }
        }
        for (payload, error) in [
            (&[255, 255, 0, 0, 42][..], Error::UnsupportedCcsid),
            (&[4, 0xb8, 0, 0, 255][..], Error::InvalidValue),
        ] {
            let bytes = frame(&[(0x3802, payload)], 0, 0);
            let reply = DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work).unwrap();
            let DiagnosticRef::Message(message) = reply.record(0).unwrap() else {
                panic!()
            };
            assert_eq!(message.raw(), payload);
            let mut out = [0xa5; 16];
            assert_eq!(
                message
                    .text()
                    .unwrap()
                    .decode_into(&mut out, work)
                    .unwrap_err()
                    .kind(),
                error
            );
            assert_eq!(out, [0xa5; 16]);
        }
    });
}

#[test]
fn caller_decode_is_atomic_on_short_output_work_and_current_policy_failures() {
    let reply = context(DatabaseLimits::default(), |ledger, work| {
        let bytes = frame(
            &[(
                0x3802,
                &[4, 0xb8, 0, 0, 0xe6, 0x97, 0xa5, 0xf0, 0x9f, 0x98, 0x80],
            )],
            0,
            0,
        );
        DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work).unwrap()
    });
    let DiagnosticRef::Message(message) = reply.record(0).unwrap() else {
        panic!()
    };
    let text = message.text().unwrap();
    context(DatabaseLimits::default(), |_ledger, work| {
        assert_eq!(text.decoded_len(work).unwrap(), 7);
        let mut out = [0xa5; 6];
        assert_eq!(
            text.decode_into(&mut out, work).unwrap_err().kind(),
            Error::OutputTooSmall
        );
        assert_eq!(out, [0xa5; 6]);
        let mut out = [0xa5; 8];
        assert_eq!(text.decode_into(&mut out, work).unwrap(), 7);
        assert_eq!(&out[..7], "日😀".as_bytes());
        assert_eq!(out[7], 0xa5);
    });
    for resource in [Resource::FrameBytes, Resource::OperationWork] {
        let mut settings = DatabaseLimits::default().settings();
        settings.set(resource, 1);
        context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
            let mut out = [0xa5; 8];
            assert_eq!(
                text.decode_into(&mut out, work).unwrap_err().kind(),
                Error::Limit
            );
            assert_eq!(out, [0xa5; 8]);
        });
    }
    for available in [7u64, 27, 28] {
        let mut settings = DatabaseLimits::default().settings();
        // Initial operation cost is separate from the 7-byte count and 21-byte remaining work.
        settings.set(Resource::OperationWork, 1 + available);
        context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
            assert_eq!(work.used(), (1, 0));
            let mut out = [0xa5; 8];
            let result = text.decode_into(&mut out, work);
            if available == 28 {
                assert_eq!(result.unwrap(), 7);
                assert_eq!(&out[..7], "日😀".as_bytes());
                assert_eq!(out[7], 0xa5);
                assert_eq!(work.used(), (29, 0));
            } else {
                assert_eq!(result.unwrap_err().kind(), Error::Limit);
                assert_eq!(out, [0xa5; 8]);
                assert_eq!(work.used(), (8, 0));
            }
        });
    }
}

#[test]
fn diagnostic_parser_rechecks_the_current_physical_backing_cap_before_ownership() {
    let payload = full();
    let bytes = frame(&[(0x3807, &payload)], 0, 0);
    for kind in [RawBackingKind::Frame, RawBackingKind::Expanded] {
        for admitted in [false, true] {
            let prepared = context(DatabaseLimits::default(), |ledger, work| {
                let raw = RawRegion::copy(kind, &bytes, ledger, work).unwrap();
                ReplyEnvelope::parse(&raw, work).unwrap()
            });
            let mut settings = DatabaseLimits::default().settings();
            // Make the other physical cap and scalar dimensions small independently. Only
            // the backing kind's cap decides admission of an already owned diagnostic frame.
            settings.set(Resource::RowBytes, 1);
            settings.set(Resource::ValueBytes, 1);
            settings.set(Resource::ChunkBytes, 1);
            settings.set(Resource::FrameBytes, 1);
            settings.set(Resource::ExpandedBytes, 1);
            let resource = match kind {
                RawBackingKind::Frame => Resource::FrameBytes,
                RawBackingKind::Expanded => Resource::ExpandedBytes,
                RawBackingKind::Row => unreachable!(),
            };
            settings.set(
                resource,
                if admitted {
                    bytes.len() as u64
                } else {
                    bytes.len() as u64 - 1
                },
            );
            context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
                let result = DiagnosticReply::parse(prepared, 37, work);
                if admitted {
                    assert_eq!(result.unwrap().record_count(), 1);
                } else {
                    assert_eq!(result.unwrap_err().kind(), Error::Limit);
                    assert_eq!(work.used(), (1, 0));
                }
            });
        }
    }
}

#[test]
fn diagnostic_count_and_parse_work_are_bounded_independently_of_unknown_and_scalar_values() {
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::Diagnostics, 1);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        let bytes = frame(&[(0x3807, &[]), (0x3801, &[])], 0, 0);
        let before = ledger.used().unwrap();
        assert_eq!(
            DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
        let bytes = frame(&[(0x7ffe, &[0; 200]), (0x3801, &[])], 0, 0);
        assert_eq!(
            DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work)
                .unwrap()
                .record_count(),
            1
        );
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::ValueBytes, 1);
    settings.set(Resource::ChunkBytes, 1);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        let payload = full();
        let bytes = frame(&[(0x3807, &payload)], 0, 0);
        assert_eq!(
            DiagnosticReply::parse(envelope(&bytes, ledger, work), 37, work)
                .unwrap()
                .record_count(),
            1
        );
    });
    let prepared = context(DatabaseLimits::default(), |ledger, work| {
        envelope(&frame(&[(0x3801, &[])], 0, 0), ledger, work)
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 1);
    context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
        assert_eq!(
            DiagnosticReply::parse(prepared, 37, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
    });
}

#[test]
fn retention_failure_releases_partial_admission_and_owner_keeps_raw_alive() {
    let limits = DatabaseLimits::default();
    let ledger = RetainedLedger::new(&limits);
    let mut session = WorkBudget::new(limits);
    let mut execution = session.execution();
    let mut work = execution.operation(&mut session).unwrap();
    let payload = full();
    let bytes = frame(&[(0x3807, &payload), (0x7ffe, b"retained main data")], 0, 0);
    let prepared = envelope(&bytes, &ledger, &mut work);
    let before = ledger.used().unwrap();
    let cap = work.limits().get(Resource::RetainedBytes);
    let occupied = ledger.lease((cap - before.0 - 64) as usize, 1).unwrap();
    assert_eq!(
        DiagnosticReply::parse(prepared, 37, &mut work)
            .unwrap_err()
            .kind(),
        Error::Limit
    );
    drop(occupied);
    assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    let reply =
        DiagnosticReply::parse(envelope(&bytes, &ledger, &mut work), 37, &mut work).unwrap();
    assert_eq!(reply.envelope().raw().expose(), bytes);
    assert!(ledger.used().unwrap().0 > LEDGER_BYTES);
    let record = reply.record(0).unwrap();
    let DiagnosticRef::Sqlca(ca) = record else {
        panic!()
    };
    let text = ca.sql_state().unwrap();
    for formatted in [
        format!("{reply:?} {reply}"),
        format!("{ca:?} {ca}"),
        format!("{text:?} {text}"),
        format!("{:?}", reply.record(1)),
    ] {
        assert!(!formatted.contains("01004"));
        assert!(!formatted.contains("opaque"));
        assert!(!formatted.contains("retained main"));
    }
    drop(reply);
    assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
}
