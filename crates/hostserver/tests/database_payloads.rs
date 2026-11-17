//! Independent complete-field fixtures; no Source runtime, host, stream decoder, or JSON adapter.
use std::{mem::size_of, sync::Arc};
use ts5250_hostserver::database::{
    error::DatabaseErrorKind as Error,
    limits::{
        DatabaseLimits, ENTRY_BYTES, LEDGER_BYTES, OperationWork, Resource, RetainedLedger,
        WorkBudget,
    },
    value::{ScalarType as Type, SqlValue, ValueDescriptor as Descriptor, ValueRef},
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
fn text_descriptor(kind: Type, width: usize, ccsid: u16) -> Descriptor {
    Descriptor::text(kind, width, -1, -2, ccsid).unwrap()
}
fn text_value(
    kind: Type,
    text: String,
    ledger: &RetainedLedger,
    work: &mut OperationWork<'_>,
) -> SqlValue {
    match kind {
        Type::Clob => SqlValue::clob(text, ledger, work),
        Type::Dbclob => SqlValue::dbclob(text, ledger, work),
        _ => SqlValue::text(text, ledger, work),
    }
    .unwrap()
}
fn assert_text(value: &SqlValue, kind: Type, expected: &str) {
    match (value.expose(), kind) {
        (
            ValueRef::Text(text),
            Type::Char
            | Type::Varchar
            | Type::LongVarchar
            | Type::Graphic
            | Type::Vargraphic
            | Type::LongVargraphic,
        )
        | (ValueRef::Clob(text), Type::Clob)
        | (ValueRef::Dbclob(text), Type::Dbclob) => assert_eq!(text, expected),
        _ => panic!("text fixture kind"),
    }
}
fn small_limits() -> DatabaseLimits {
    let mut settings = DatabaseLimits::default().settings();
    for r in [
        Resource::FrameBytes,
        Resource::ExpandedBytes,
        Resource::SqlUtf8Bytes,
        Resource::SqlHostBytes,
        Resource::ChunkBytes,
        Resource::ValueBytes,
        Resource::RowBytes,
    ] {
        settings.set(r, 128);
    }
    settings.set(Resource::RetainedBytes, 512);
    DatabaseLimits::new(settings).unwrap()
}

#[test]
fn fixed_text_preserves_padding_and_complete_mixed_and_two_byte_boundaries() {
    for (kind, ccsid, input, expected_text, expected) in [
        (Type::Char, 37, "A", "A  ", &[0xC1, 0x40, 0x40][..]),
        (
            Type::Char,
            1200,
            "A",
            "A  ",
            &[0, 0x41, 0, 0x20, 0, 0x20][..],
        ),
        (
            Type::Graphic,
            300,
            "一",
            "一\u{3000}",
            &[0x45, 0x41, 0x40, 0x40][..],
        ),
        (
            Type::Graphic,
            16684,
            "一",
            "一\u{3000}",
            &[0x45, 0x41, 0x40, 0x40][..],
        ),
        (
            Type::Char,
            930,
            "一",
            "一  ",
            &[0x0E, 0x45, 0x41, 0x0F, 0x40, 0x40][..],
        ),
        (Type::Char, 1208, "é", "é  ", &[0xC3, 0xA9, 0x20, 0x20][..]),
    ] {
        context(DatabaseLimits::default(), |ledger, work| {
            let descriptor = text_descriptor(kind, expected.len(), ccsid);
            assert_eq!(descriptor.ccsid(), Some(ccsid));
            assert_eq!((descriptor.precision(), descriptor.scale()), (-1, -2));
            let value = text_value(kind, input.to_owned(), ledger, work);
            let mut out = vec![0xA5; expected.len() + 3];
            assert_eq!(
                descriptor.encoded_len(&value, work).unwrap(),
                expected.len()
            );
            descriptor.encode_into(&value, &mut out, work).unwrap();
            assert_eq!(&out[..expected.len()], expected);
            assert_eq!(&out[expected.len()..], &[0xA5; 3]);
            let decoded = descriptor.decode(expected, ledger, work).unwrap();
            assert_text(&decoded, kind, expected_text);
        });
    }
}

#[test]
fn variable_prefix_units_follow_native_form_and_ignore_unused_invalid_tail() {
    for (kind, ccsid, text, expected) in [
        (Type::Varchar, 1208, "é", &[0, 2, 0xC3, 0xA9, 0, 0][..]),
        (Type::LongVarchar, 37, "A", &[0, 1, 0xC1, 0, 0][..]),
        (
            Type::Varchar,
            1200,
            "😀A",
            &[0, 6, 0xD8, 0x3D, 0xDE, 0, 0, 0x41, 0][..],
        ),
        (
            Type::Vargraphic,
            1200,
            "😀A",
            &[0, 3, 0xD8, 0x3D, 0xDE, 0, 0, 0x41, 0, 0][..],
        ),
        (
            Type::LongVargraphic,
            13488,
            "😀A",
            &[0, 3, 0xD8, 0x3D, 0xDE, 0, 0, 0x41, 0, 0][..],
        ),
        (Type::Vargraphic, 300, "一", &[0, 1, 0x45, 0x41, 0, 0][..]),
        (
            Type::Varchar,
            930,
            "一",
            &[0, 4, 0x0E, 0x45, 0x41, 0x0F, 0, 0][..],
        ),
    ] {
        context(DatabaseLimits::default(), |ledger, work| {
            let descriptor = text_descriptor(kind, expected.len(), ccsid);
            let value = text_value(kind, text.to_owned(), ledger, work);
            let mut out = vec![0xA5; expected.len() + 2];
            descriptor.encode_into(&value, &mut out, work).unwrap();
            assert_eq!(&out[..expected.len()], expected);
            assert_eq!(&out[expected.len()..], &[0xA5; 2]);
            let mut peer = expected.to_vec();
            let unit = if matches!(kind, Type::Vargraphic | Type::LongVargraphic) {
                2
            } else {
                1
            };
            let end = 2 + usize::from(u16::from_be_bytes([peer[0], peer[1]])) * unit;
            peer[end..].fill(0xFF);
            assert_text(&descriptor.decode(&peer, ledger, work).unwrap(), kind, text);
        });
    }
}

#[test]
fn fixed_binary_varbinary_and_inline_lob_classes_have_independent_wire_oracles() {
    for (kind, input, expected, decoded) in [
        (
            Type::Binary,
            &[0xAB, 0][..],
            &[0xAB, 0, 0, 0][..],
            &[0xAB, 0, 0, 0][..],
        ),
        (
            Type::Varbinary,
            &[0xFE, 0][..],
            &[0, 2, 0xFE, 0, 0, 0][..],
            &[0xFE, 0][..],
        ),
        (
            Type::Blob,
            &[0xFE, 0][..],
            &[0, 0, 0, 2, 0xFE, 0, 0, 0][..],
            &[0xFE, 0][..],
        ),
    ] {
        context(DatabaseLimits::default(), |ledger, work| {
            let descriptor = Descriptor::new(kind, expected.len(), 0, 0).unwrap();
            let value = if kind == Type::Blob {
                SqlValue::blob(input.to_vec(), ledger, work)
            } else {
                SqlValue::binary(input.to_vec(), ledger, work)
            }
            .unwrap();
            let mut out = vec![0xA5; expected.len() + 2];
            descriptor.encode_into(&value, &mut out, work).unwrap();
            assert_eq!(&out[..expected.len()], expected);
            assert_eq!(&out[expected.len()..], &[0xA5; 2]);
            let decoded_value = descriptor.decode(expected, ledger, work).unwrap();
            match (decoded_value.expose(), kind) {
                (ValueRef::Binary(bytes), Type::Binary | Type::Varbinary)
                | (ValueRef::Blob(bytes), Type::Blob) => assert_eq!(bytes, decoded),
                _ => panic!("binary fixture kind"),
            }
            if kind != Type::Binary {
                let mut peer = expected.to_vec();
                peer[expected.len() - 2..].fill(0xFF);
                let value = descriptor.decode(&peer, ledger, work).unwrap();
                assert!(
                    matches!(value.expose(), ValueRef::Binary(bytes) | ValueRef::Blob(bytes) if bytes == decoded)
                );
            }
        });
    }
    for (kind, ccsid, text, expected) in [
        (Type::Clob, 37, "A", &[0, 0, 0, 1, 0xC1, 0, 0, 0][..]),
        (Type::Clob, 1208, "é", &[0, 0, 0, 2, 0xC3, 0xA9, 0, 0][..]),
        (
            Type::Dbclob,
            1200,
            "😀A",
            &[0, 0, 0, 3, 0xD8, 0x3D, 0xDE, 0, 0, 0x41, 0, 0][..],
        ),
        (Type::Dbclob, 300, "一", &[0, 0, 0, 1, 0x45, 0x41, 0, 0][..]),
    ] {
        context(DatabaseLimits::default(), |ledger, work| {
            let descriptor = text_descriptor(kind, expected.len(), ccsid);
            let value = text_value(kind, text.to_owned(), ledger, work);
            let mut out = vec![0xA5; expected.len() + 1];
            descriptor.encode_into(&value, &mut out, work).unwrap();
            assert_eq!(&out[..expected.len()], expected);
            assert_eq!(out[expected.len()], 0xA5);
            let mut peer = expected.to_vec();
            peer[expected.len() - 2..].fill(0xFF);
            assert_text(&descriptor.decode(&peer, ledger, work).unwrap(), kind, text);
        });
    }
}

#[test]
fn boolean_all_bytes_have_exact_two_value_admission_and_keep_raw_on_failure() {
    context(DatabaseLimits::default(), |ledger, work| {
        let descriptor = Descriptor::new(Type::Boolean, 1, 0, 0).unwrap();
        for byte in 0..=255 {
            let raw = ledger.bytes(vec![byte]).unwrap();
            let before = ledger.used().unwrap();
            let decoded = descriptor.decode(raw.expose().expose(), ledger, work);
            if byte == 0xF0 || byte == 0xF1 {
                let decoded = decoded.unwrap();
                assert!(
                    matches!(decoded.expose(), ValueRef::Boolean(value) if *value == (byte == 0xF1))
                );
                let input = SqlValue::boolean(byte == 0xF1, ledger, work).unwrap();
                let mut out = [0xCC; 2];
                descriptor.encode_into(&input, &mut out, work).unwrap();
                assert_eq!(out, [byte, 0xCC]);
            } else {
                assert_eq!(decoded.unwrap_err().kind(), Error::InvalidValue);
                assert_eq!(ledger.used().unwrap(), before);
                assert_eq!(raw.expose().expose(), &[byte]);
            }
        }
    });
}

#[test]
fn empty_minimum_and_malformed_field_shapes_are_checked_without_guessing_codecs() {
    for (kind, prefix) in [(Type::Varbinary, 2), (Type::Blob, 4)] {
        for width in 0..prefix {
            assert!(Descriptor::new(kind, width, 0, 0).is_err());
        }
    }
    for (kind, ccsid, width) in [
        (Type::Varchar, 37, 1),
        (Type::Vargraphic, 1200, 3),
        (Type::Clob, 37, 3),
        (Type::Dbclob, 1200, 5),
        (Type::Char, 1200, 1),
    ] {
        assert!(Descriptor::text(kind, width, 0, 0, ccsid).is_err());
    }
    for width in [0, 2] {
        assert!(Descriptor::new(Type::Boolean, width, 0, 0).is_err());
    }
    for (kind, ccsid) in [
        (Type::Char, 65535),
        (Type::Char, 65534),
        (Type::Graphic, 37),
        (Type::Vargraphic, 930),
        (Type::Dbclob, 939),
        (Type::Graphic, 1202),
    ] {
        assert_eq!(
            Descriptor::text(kind, 8, 0, 0, ccsid).unwrap_err().kind(),
            Error::UnsupportedCcsid
        );
    }
    assert!(Descriptor::new(Type::Char, 1, 0, 0).is_err());
    assert!(Descriptor::text(Type::Binary, 1, 0, 0, 37).is_err());
    context(DatabaseLimits::default(), |ledger, work| {
        for (kind, width, ccsid) in [
            (Type::Char, 0, 37),
            (Type::Varchar, 2, 1208),
            (Type::Vargraphic, 2, 1200),
            (Type::Clob, 4, 37),
            (Type::Dbclob, 4, 300),
        ] {
            let descriptor = text_descriptor(kind, width, ccsid);
            let value = text_value(kind, String::new(), ledger, work);
            let mut out = vec![0xCC; width + 1];
            descriptor.encode_into(&value, &mut out, work).unwrap();
            assert!(out[..width].iter().all(|&v| v == 0));
            assert_eq!(out[width], 0xCC);
            assert_text(
                &descriptor.decode(&out[..width], ledger, work).unwrap(),
                kind,
                "",
            );
        }
        for (descriptor, bytes, error) in [
            (
                text_descriptor(Type::Varchar, 4, 1208),
                &[0, 3, 0x41, 0x41][..],
                Error::InvalidLength,
            ),
            (
                text_descriptor(Type::Varchar, 4, 1208),
                &[0, 1, 0xC3, 0][..],
                Error::InvalidValue,
            ),
            (
                text_descriptor(Type::Varchar, 5, 1200),
                &[0, 1, 0, 0xFF, 0xFF][..],
                Error::InvalidValue,
            ),
            (
                text_descriptor(Type::Char, 4, 930),
                &[0x0E, 0x45, 0x41, 0][..],
                Error::InvalidValue,
            ),
            (
                text_descriptor(Type::Graphic, 2, 1200),
                &[0xD8, 0][..],
                Error::InvalidValue,
            ),
            (
                Descriptor::new(Type::Blob, 5, 0, 0).unwrap(),
                &[0xFF, 0xFF, 0xFF, 0xFF, 0][..],
                Error::InvalidLength,
            ),
            (
                text_descriptor(Type::Dbclob, 6, 1200),
                &[0, 0, 0, 2, 0, 0x41][..],
                Error::InvalidLength,
            ),
        ] {
            let before = ledger.used().unwrap();
            assert_eq!(
                descriptor.decode(bytes, ledger, work).unwrap_err().kind(),
                error
            );
            assert_eq!(ledger.used().unwrap(), before);
            for short in 0..bytes.len() {
                assert!(descriptor.decode(&bytes[..short], ledger, work).is_err());
            }
        }
    });
}

#[test]
fn type_conversion_width_and_prefix_overflow_failures_preserve_entire_output() {
    context(DatabaseLimits::default(), |ledger, work| {
        let text = SqlValue::text("😀".to_owned(), ledger, work).unwrap();
        let binary = SqlValue::binary(vec![0xAB], ledger, work).unwrap();
        let clob = SqlValue::clob("A".to_owned(), ledger, work).unwrap();
        let blob = SqlValue::blob(vec![0xAB], ledger, work).unwrap();
        for (descriptor, value, expected) in [
            (
                text_descriptor(Type::Char, 4, 37),
                &text,
                Error::InvalidValue,
            ),
            (
                text_descriptor(Type::Char, 3, 1208),
                &text,
                Error::InvalidLength,
            ),
            (
                text_descriptor(Type::Clob, 8, 37),
                &text,
                Error::InvalidValue,
            ),
            (
                text_descriptor(Type::Char, 8, 37),
                &clob,
                Error::InvalidValue,
            ),
            (
                Descriptor::new(Type::Binary, 8, 0, 0).unwrap(),
                &blob,
                Error::InvalidValue,
            ),
            (
                Descriptor::new(Type::Blob, 8, 0, 0).unwrap(),
                &binary,
                Error::InvalidValue,
            ),
            (
                Descriptor::new(Type::Boolean, 1, 0, 0).unwrap(),
                &binary,
                Error::InvalidValue,
            ),
        ] {
            let mut out = [0xCC; 12];
            assert_eq!(
                descriptor
                    .encode_into(value, &mut out, work)
                    .unwrap_err()
                    .kind(),
                expected
            );
            assert_eq!(out, [0xCC; 12]);
        }
        for (descriptor, value) in [
            (text_descriptor(Type::Varchar, 8, 1208), &text),
            (Descriptor::new(Type::Varbinary, 8, 0, 0).unwrap(), &binary),
        ] {
            let mut out = [0xCC; 10];
            assert_eq!(
                descriptor
                    .encode_into(value, &mut out[..7], work)
                    .unwrap_err()
                    .kind(),
                Error::OutputTooSmall
            );
            assert_eq!(out, [0xCC; 10]);
        }
        for kind in [Type::Varchar, Type::Vargraphic, Type::Varbinary] {
            let count = 65536;
            let (descriptor, value) = if kind == Type::Varbinary {
                (
                    Descriptor::new(kind, count + 2, 0, 0).unwrap(),
                    SqlValue::binary(vec![1; count], ledger, work).unwrap(),
                )
            } else {
                let unit = if kind == Type::Vargraphic { 2 } else { 1 };
                (
                    text_descriptor(kind, count * unit + 2, if unit == 2 { 1200 } else { 1208 }),
                    SqlValue::text("A".repeat(count), ledger, work).unwrap(),
                )
            };
            let mut out = vec![0xCC; descriptor.width() + 1];
            assert_eq!(
                descriptor
                    .encode_into(&value, &mut out, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
            assert!(out.iter().all(|&v| v == 0xCC));
        }
    });
}

#[test]
fn retained_capacity_utf8_expansion_raw_typed_sharing_and_work_rejection_are_bounded() {
    context(small_limits(), |ledger, work| {
        for kind in [Type::Char, Type::Clob, Type::Dbclob] {
            let mut text = String::with_capacity(1024);
            text.push('A');
            let result = match kind {
                Type::Clob => SqlValue::clob(text, ledger, work),
                Type::Dbclob => SqlValue::dbclob(text, ledger, work),
                _ => SqlValue::text(text, ledger, work),
            };
            assert_eq!(result.unwrap_err().kind(), Error::Limit);
        }
        for blob in [false, true] {
            let mut bytes = Vec::with_capacity(1024);
            bytes.push(1);
            let result = if blob {
                SqlValue::blob(bytes, ledger, work)
            } else {
                SqlValue::binary(bytes, ledger, work)
            };
            assert_eq!(result.unwrap_err().kind(), Error::Limit);
        }
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
        let raw = ledger.bytes(vec![0, 0x41]).unwrap();
        let descriptor = text_descriptor(Type::Char, 2, 1200);
        let typed = Arc::new(
            descriptor
                .decode(raw.expose().expose(), ledger, work)
                .unwrap(),
        );
        assert_eq!(typed.retained_bytes(), size_of::<SqlValue>() + 1);
        let shared = typed.clone();
        let total =
            LEDGER_BYTES + raw.charged_bytes() + typed.retained_bytes() as u64 + ENTRY_BYTES;
        assert_eq!(ledger.used().unwrap(), (total, 2));
        drop(typed);
        assert_eq!(ledger.used().unwrap(), (total, 2));
        drop(shared);
        assert_eq!(
            ledger.used().unwrap(),
            (LEDGER_BYTES + raw.charged_bytes(), 1)
        );
        drop(raw);
        let occupied = ledger.allocate_bytes(300).unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            descriptor
                .decode(&[0, 0x41], ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
        drop(occupied);
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::ChunkBytes, 1);
    settings.set(Resource::ValueBytes, 2);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        let descriptor = text_descriptor(Type::Char, 2, 1200);
        let before = ledger.used().unwrap();
        assert_eq!(
            descriptor
                .decode(&[0x08, 0], ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
    });
    let (value, descriptor) = context(DatabaseLimits::default(), |ledger, work| {
        (
            SqlValue::text("A".to_owned(), ledger, work).unwrap(),
            text_descriptor(Type::Varchar, 6, 1208),
        )
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 4);
    context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
        let mut out = [0xCC; 8];
        assert_eq!(
            descriptor
                .encode_into(&value, &mut out, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(out, [0xCC; 8]);
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 32);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        let before = ledger.used().unwrap();
        assert_eq!(
            descriptor
                .decode(&[0, 1, b'A', 0, 0, 0], ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
    });
}

#[test]
fn empty_binary_fields_and_secret_payload_inspection_preserve_native_types() {
    context(DatabaseLimits::default(), |ledger, work| {
        for (kind, width) in [(Type::Binary, 0), (Type::Varbinary, 2), (Type::Blob, 4)] {
            let value = if kind == Type::Blob {
                SqlValue::blob(Vec::new(), ledger, work)
            } else {
                SqlValue::binary(Vec::new(), ledger, work)
            }
            .unwrap();
            let descriptor = Descriptor::new(kind, width, 0, 0).unwrap();
            let mut out = vec![0xCC; width + 1];
            descriptor.encode_into(&value, &mut out, work).unwrap();
            assert!(out[..width].iter().all(|&v| v == 0));
            assert_eq!(out[width], 0xCC);
        }
        for value in [
            SqlValue::text("PRIVATE_CANARY".to_owned(), ledger, work).unwrap(),
            SqlValue::clob("PRIVATE_CANARY".to_owned(), ledger, work).unwrap(),
            SqlValue::dbclob("PRIVATE_CANARY".to_owned(), ledger, work).unwrap(),
            SqlValue::binary(b"PRIVATE_CANARY".to_vec(), ledger, work).unwrap(),
            SqlValue::blob(b"PRIVATE_CANARY".to_vec(), ledger, work).unwrap(),
            SqlValue::boolean(true, ledger, work).unwrap(),
        ] {
            assert_eq!(
                format!("{value:?} {value}"),
                "SqlValue { redacted } SqlValue { redacted }"
            );
            assert_eq!(
                format!("{:?} {}", value.expose(), value.expose()),
                "ValueRef { redacted } ValueRef { redacted }"
            );
        }
    });
    for source in [
        include_str!("../src/database/value.rs"),
        include_str!("../src/database/value/layout.rs"),
    ] {
        for dependency in [
            "crate::program",
            "crate::client",
            "tokio::",
            "std::net",
            "std::process",
            "std::fs",
        ] {
            assert!(!source.contains(dependency));
        }
    }
}
