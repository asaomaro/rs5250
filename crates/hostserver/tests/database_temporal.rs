//! Independent ISO component/byte oracles; no timezone, calendar library, host, or Source runtime.
use std::{mem::size_of, sync::Arc};
use ts5250_hostserver::database::{
    error::DatabaseErrorKind as Error,
    limits::{
        DatabaseLimits, ENTRY_BYTES, LEDGER_BYTES, OperationWork, Resource, RetainedLedger,
        WorkBudget,
    },
    temporal::{Date, Time, Timestamp},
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
/// Literal repertoire mapping is independent of StrictCodec and the temporal formatter.
fn wire(text: &str, ccsid: u16) -> Vec<u8> {
    text.bytes()
        .map(|byte| {
            if ccsid == 1208 {
                byte
            } else {
                match byte {
                    b'0'..=b'9' => 0xF0 + (byte - b'0'),
                    b'-' => 0x60,
                    b'.' => 0x4B,
                    _ => panic!("fixture repertoire"),
                }
            }
        })
        .collect()
}
fn descriptor(kind: Type, width: usize, scale: i16, ccsid: u16) -> Descriptor {
    Descriptor::temporal(kind, width, i16::MIN, scale, ccsid).unwrap()
}
fn timestamp(precision: usize, hour: u8) -> Timestamp {
    Timestamp::new(
        Date::new(2000, 2, 29).unwrap(),
        Time::new(
            hour,
            if hour == 24 { 0 } else { 59 },
            if hour == 24 { 0 } else { 59 },
        )
        .unwrap(),
        if hour == 24 {
            vec![0; precision]
        } else {
            b"123456789000"[..precision]
                .iter()
                .map(|v| v - b'0')
                .collect()
        },
    )
    .unwrap()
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
fn date_and_time_oracles_preserve_gregorian_components_and_hour24_in_each_codec() {
    for ccsid in [1208, 37, 930] {
        for (year, month, day, ascii) in [
            (1, 1, 1, "0001-01-01"),
            (9999, 12, 31, "9999-12-31"),
            (2000, 2, 29, "2000-02-29"),
            (1500, 2, 28, "1500-02-28"),
            (1600, 2, 29, "1600-02-29"),
            (1582, 10, 10, "1582-10-10"),
        ] {
            context(DatabaseLimits::default(), |ledger, work| {
                let descriptor = descriptor(Type::Date, 10, i16::MAX, ccsid);
                assert_eq!(
                    (
                        descriptor.precision(),
                        descriptor.scale(),
                        descriptor.ccsid()
                    ),
                    (i16::MIN, i16::MAX, Some(ccsid))
                );
                let value =
                    SqlValue::date(Date::new(year, month, day).unwrap(), ledger, work).unwrap();
                let mut out = [0xA5; 12];
                assert_eq!(descriptor.encoded_len(&value, work).unwrap(), 10);
                descriptor.encode_into(&value, &mut out, work).unwrap();
                assert_eq!(&out[..10], wire(ascii, ccsid));
                assert_eq!(&out[10..], &[0xA5; 2]);
                let decoded = descriptor
                    .decode(&wire(ascii, ccsid), ledger, work)
                    .unwrap();
                assert!(
                    matches!(decoded.expose(), ValueRef::Date(date) if date.components() == &[year, u16::from(month), u16::from(day)])
                );
            });
        }
        for (hour, minute, second, ascii) in [
            (0, 0, 0, "00.00.00"),
            (23, 59, 59, "23.59.59"),
            (24, 0, 0, "24.00.00"),
        ] {
            context(DatabaseLimits::default(), |ledger, work| {
                let descriptor = descriptor(Type::Time, 8, i16::MIN, ccsid);
                let value =
                    SqlValue::time(Time::new(hour, minute, second).unwrap(), ledger, work).unwrap();
                let mut out = [0xA5; 10];
                descriptor.encode_into(&value, &mut out, work).unwrap();
                assert_eq!(&out[..8], wire(ascii, ccsid));
                assert_eq!(&out[8..], &[0xA5; 2]);
                let decoded = descriptor.decode(&out[..8], ledger, work).unwrap();
                assert!(
                    matches!(decoded.expose(), ValueRef::Time(time) if time.components() == &[hour, minute, second])
                );
            });
        }
    }
}

#[test]
fn timestamp_all_fraction_precisions_keep_exact_digits_including_trailing_zeros() {
    for precision in 0..=12 {
        for ccsid in [1208, 37] {
            context(DatabaseLimits::default(), |ledger, work| {
                let width = if precision == 0 { 19 } else { 20 + precision };
                let descriptor = descriptor(Type::Timestamp, width, precision as i16, ccsid);
                let input = timestamp(precision, 23);
                let expected_fraction = input.fraction().to_vec();
                let value = SqlValue::timestamp(input, ledger, work).unwrap();
                let expected = if precision == 0 {
                    "2000-02-29-23.59.59".to_owned()
                } else {
                    format!("2000-02-29-23.59.59.{}", &"123456789000"[..precision])
                };
                let expected_wire = wire(&expected, ccsid);
                let mut out = [0xA5; 35];
                assert_eq!(descriptor.encoded_len(&value, work).unwrap(), width);
                assert_eq!(
                    descriptor.encode_into(&value, &mut out, work).unwrap(),
                    width
                );
                assert_eq!(&out[..width], expected_wire);
                assert!(out[width..].iter().all(|&byte| byte == 0xA5));
                let decoded = descriptor.decode(&expected_wire, ledger, work).unwrap();
                let ValueRef::Timestamp(timestamp) = decoded.expose() else {
                    panic!("timestamp fixture")
                };
                assert_eq!(timestamp.date().components(), &[2000, 2, 29]);
                assert_eq!(timestamp.time().components(), &[23, 59, 59]);
                assert_eq!(timestamp.precision(), precision as u8);
                assert_eq!(timestamp.fraction(), expected_fraction);
            });
        }
    }
    context(DatabaseLimits::default(), |ledger, work| {
        for precision in [0, 12] {
            let descriptor = descriptor(
                Type::Timestamp,
                if precision == 0 { 19 } else { 32 },
                precision as i16,
                1208,
            );
            let input = Timestamp::new(
                Date::new(9999, 12, 31).unwrap(),
                Time::new(24, 0, 0).unwrap(),
                vec![0; precision],
            )
            .unwrap();
            let value = SqlValue::timestamp(input, ledger, work).unwrap();
            let expected = if precision == 0 {
                "9999-12-31-24.00.00"
            } else {
                "9999-12-31-24.00.00.000000000000"
            };
            let mut out = [0xA5; 34];
            descriptor.encode_into(&value, &mut out, work).unwrap();
            assert_eq!(&out[..descriptor.width()], expected.as_bytes());
            let decoded = descriptor
                .decode(expected.as_bytes(), ledger, work)
                .unwrap();
            assert!(
                matches!(decoded.expose(), ValueRef::Timestamp(t) if t.date().components() == &[9999, 12, 31] && t.time().components() == &[24, 0, 0] && t.fraction() == vec![0; precision])
            );
        }
    });
}

#[test]
fn subnanosecond_digits_have_independent_nonzero_wire_oracles() {
    for digits in ["123456789012", "123456789123"] {
        for precision in [10, 11, 12] {
            for ccsid in [37, 1208] {
                context(DatabaseLimits::default(), |ledger, work| {
                    let fraction = &digits[..precision];
                    let expected_digits: Vec<u8> =
                        fraction.bytes().map(|digit| digit - b'0').collect();
                    let expected = wire(&format!("2024-02-29-12.34.56.{fraction}"), ccsid);
                    let descriptor =
                        descriptor(Type::Timestamp, expected.len(), precision as i16, ccsid);
                    let input = Timestamp::new(
                        Date::new(2024, 2, 29).unwrap(),
                        Time::new(12, 34, 56).unwrap(),
                        expected_digits.clone(),
                    )
                    .unwrap();
                    let value = SqlValue::timestamp(input, ledger, work).unwrap();
                    let mut out = [0xA5; 34];
                    descriptor.encode_into(&value, &mut out, work).unwrap();
                    assert_eq!(&out[..expected.len()], expected);
                    assert!(out[expected.len()..].iter().all(|&byte| byte == 0xA5));
                    let decoded = descriptor.decode(&expected, ledger, work).unwrap();
                    assert!(matches!(decoded.expose(), ValueRef::Timestamp(timestamp)
                    if timestamp.precision() == precision as u8 && timestamp.fraction() == expected_digits));
                });
            }
        }
    }
}

#[test]
fn component_validation_rejects_invalid_calendar_clock_and_fraction_values() {
    for (year, month, day) in [
        (0, 1, 1),
        (10000, 1, 1),
        (2000, 0, 1),
        (2000, 13, 1),
        (2000, 1, 0),
        (2000, 1, 32),
        (1900, 2, 29),
        (1500, 2, 29),
        (2001, 2, 29),
        (2000, 4, 31),
    ] {
        assert_eq!(
            Date::new(year, month, day).unwrap_err().kind(),
            Error::InvalidValue
        );
    }
    for (year, february) in [(2000, 29), (2001, 28), (100, 28), (400, 29)] {
        for (month, maximum) in [
            (1, 31),
            (2, february),
            (3, 31),
            (4, 30),
            (5, 31),
            (6, 30),
            (7, 31),
            (8, 31),
            (9, 30),
            (10, 31),
            (11, 30),
            (12, 31),
        ] {
            assert!(Date::new(year, month, maximum).is_ok());
            assert!(Date::new(year, month, maximum + 1).is_err());
        }
    }
    for (hour, minute, second) in [
        (25, 0, 0),
        (0, 60, 0),
        (0, 0, 60),
        (24, 1, 0),
        (24, 0, 1),
        (255, 0, 0),
    ] {
        assert_eq!(
            Time::new(hour, minute, second).unwrap_err().kind(),
            Error::InvalidValue
        );
    }
    for fraction in [vec![10], vec![0; 13], vec![0, 0, 255]] {
        assert_eq!(
            Timestamp::new(
                Date::new(2000, 1, 1).unwrap(),
                Time::new(0, 0, 0).unwrap(),
                fraction
            )
            .unwrap_err()
            .kind(),
            Error::InvalidValue
        );
    }
    for fraction in [
        vec![1],
        vec![0, 0, 1],
        vec![0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    ] {
        assert_eq!(
            Timestamp::new(
                Date::new(2000, 1, 1).unwrap(),
                Time::new(24, 0, 0).unwrap(),
                fraction
            )
            .unwrap_err()
            .kind(),
            Error::InvalidValue
        );
    }
}

#[test]
fn descriptor_and_wire_shape_validation_reject_non_iso_without_normalization() {
    for (kind, width, scale) in [
        (Type::Date, 9, 0),
        (Type::Date, 11, 0),
        (Type::Time, 7, 0),
        (Type::Time, 9, 0),
        (Type::Timestamp, 20, 0),
        (Type::Timestamp, 20, 1),
        (Type::Timestamp, 19, 1),
        (Type::Timestamp, 33, 13),
        (Type::Timestamp, 32, -1),
        (Type::Timestamp, 32, i16::MIN),
    ] {
        assert!(Descriptor::temporal(kind, width, 0, scale, 1208).is_err());
    }
    for ccsid in [300, 16684, 1200, 13488, 1202, 65535, 65534] {
        assert_eq!(
            Descriptor::temporal(Type::Date, 10, 0, 0, ccsid)
                .unwrap_err()
                .kind(),
            Error::UnsupportedCcsid
        );
    }
    assert!(Descriptor::new(Type::Date, 10, 0, 0).is_err());
    assert!(Descriptor::text(Type::Time, 8, 0, 0, 37).is_err());
    assert!(Descriptor::temporal(Type::Signed32, 4, 0, 0, 37).is_err());
    context(DatabaseLimits::default(), |ledger, work| {
        for (kind, scale, ascii) in [
            (Type::Date, 0, "0000-01-01"),
            (Type::Date, 0, "1500-02-29"),
            (Type::Date, 0, "2000/01/01"),
            (Type::Date, 0, "01/01/2000"),
            (Type::Date, 0, "200A-01-01"),
            (Type::Time, 0, "24.00.01"),
            (Type::Time, 0, "24.01.00"),
            (Type::Time, 0, "23:59:59"),
            (Type::Time, 0, "23.59.60"),
            (Type::Timestamp, 0, "2000-01-01T00.00.00"),
            (Type::Timestamp, 12, "2000-01-01-24.00.00.000000000001"),
            (Type::Timestamp, 12, "2000-01-01-24.00.01.000000000000"),
            (Type::Timestamp, 1, "2000-01-01-00.00.00,1"),
            (Type::Timestamp, 1, "2000-01-01-00.00.00.X"),
        ] {
            let width = match kind {
                Type::Date => 10,
                Type::Time => 8,
                _ => {
                    if scale == 0 {
                        19
                    } else {
                        20 + scale as usize
                    }
                }
            };
            let descriptor = descriptor(kind, width, scale, 1208);
            let before = ledger.used().unwrap();
            assert_eq!(
                descriptor
                    .decode(ascii.as_bytes(), ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidValue
            );
            assert_eq!(ledger.used().unwrap(), before);
        }
        let descriptor = descriptor(Type::Date, 10, 0, 37);
        let valid = wire("2000-01-01", 37);
        let mut malformed = valid.clone();
        malformed[0] = 0xA1;
        assert_eq!(
            descriptor
                .decode(&malformed, ledger, work)
                .unwrap_err()
                .kind(),
            Error::InvalidValue
        );
        for length in 0..10 {
            assert_eq!(
                descriptor
                    .decode(&valid[..length], ledger, work)
                    .unwrap_err()
                    .kind(),
                Error::InvalidLength
            );
        }
        let mut extra = valid;
        extra.push(0xF0);
        assert_eq!(
            descriptor.decode(&extra, ledger, work).unwrap_err().kind(),
            Error::InvalidLength
        );
    });
}

#[test]
fn kind_precision_short_output_and_work_failures_preserve_every_caller_byte() {
    let (date, time, timestamp, text) = context(DatabaseLimits::default(), |ledger, work| {
        (
            SqlValue::date(Date::new(2000, 2, 29).unwrap(), ledger, work).unwrap(),
            SqlValue::time(Time::new(24, 0, 0).unwrap(), ledger, work).unwrap(),
            SqlValue::timestamp(timestamp(12, 23), ledger, work).unwrap(),
            SqlValue::text("2000-02-29".to_owned(), ledger, work).unwrap(),
        )
    });
    context(DatabaseLimits::default(), |_ledger, work| {
        for (descriptor, value, error) in [
            (
                descriptor(Type::Date, 10, 0, 1208),
                &time,
                Error::InvalidValue,
            ),
            (
                descriptor(Type::Date, 10, 0, 1208),
                &text,
                Error::InvalidValue,
            ),
            (
                Descriptor::text(Type::Char, 10, 0, 0, 1208).unwrap(),
                &date,
                Error::InvalidValue,
            ),
            (
                descriptor(Type::Timestamp, 19, 0, 1208),
                &timestamp,
                Error::InvalidValue,
            ),
            (
                descriptor(Type::Timestamp, 31, 11, 1208),
                &timestamp,
                Error::InvalidValue,
            ),
        ] {
            let mut out = [0xA5; 34];
            assert_eq!(
                descriptor
                    .encode_into(value, &mut out, work)
                    .unwrap_err()
                    .kind(),
                error
            );
            assert_eq!(out, [0xA5; 34]);
        }
        for (descriptor, value) in [
            (descriptor(Type::Date, 10, 0, 37), &date),
            (descriptor(Type::Time, 8, 0, 37), &time),
            (descriptor(Type::Timestamp, 32, 12, 37), &timestamp),
        ] {
            let mut out = [0xA5; 34];
            assert_eq!(
                descriptor
                    .encode_into(value, &mut out[..descriptor.width() - 1], work)
                    .unwrap_err()
                    .kind(),
                Error::OutputTooSmall
            );
            assert_eq!(out, [0xA5; 34]);
        }
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 63);
    context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
        let mut out = [0xA5; 12];
        assert_eq!(
            descriptor(Type::Date, 10, 0, 1208)
                .encode_into(&date, &mut out, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(out, [0xA5; 12]);
    });
}

#[test]
fn timestamp_capacity_raw_typed_lifetimes_and_failed_admission_remain_accounted() {
    context(DatabaseLimits::default(), |ledger, work| {
        let mut digits = Vec::with_capacity(257);
        digits.extend_from_slice(&[1, 2, 0]);
        let actual = digits.capacity();
        let value = SqlValue::timestamp(
            Timestamp::new(
                Date::new(2000, 1, 1).unwrap(),
                Time::new(0, 0, 0).unwrap(),
                digits,
            )
            .unwrap(),
            ledger,
            work,
        )
        .unwrap();
        assert_eq!(value.retained_bytes(), size_of::<SqlValue>() + actual);
        assert_eq!(
            ledger.used().unwrap(),
            (
                LEDGER_BYTES + value.retained_bytes() as u64 + ENTRY_BYTES,
                1
            )
        );
    });
    context(small_limits(), |ledger, work| {
        let mut digits = Vec::with_capacity(1024);
        digits.push(0);
        let timestamp = Timestamp::new(
            Date::new(2000, 1, 1).unwrap(),
            Time::new(24, 0, 0).unwrap(),
            digits,
        )
        .unwrap();
        assert_eq!(
            SqlValue::timestamp(timestamp, ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
        let descriptor = descriptor(Type::Timestamp, 32, 12, 1208);
        let raw = ledger
            .bytes(b"2000-01-01-24.00.00.000000000000".to_vec())
            .unwrap();
        let typed = Arc::new(
            descriptor
                .decode(raw.expose().expose(), ledger, work)
                .unwrap(),
        );
        let shared = typed.clone();
        assert_eq!(typed.retained_bytes(), size_of::<SqlValue>() + 12);
        let total =
            LEDGER_BYTES + raw.charged_bytes() + typed.retained_bytes() as u64 + ENTRY_BYTES;
        assert_eq!(ledger.used().unwrap(), (total, 2));
        drop(typed);
        drop(raw);
        assert_eq!(
            ledger.used().unwrap(),
            (
                LEDGER_BYTES + shared.retained_bytes() as u64 + ENTRY_BYTES,
                1
            )
        );
        drop(shared);
        let occupied = ledger.allocate_bytes(300).unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            descriptor
                .decode(b"2000-01-01-24.00.00.000000000000", ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
        drop(occupied);
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 280);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        let before = ledger.used().unwrap();
        assert_eq!(
            descriptor(Type::Timestamp, 32, 12, 1208)
                .decode(b"2000-01-01-24.00.00.000000000000", ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::ChunkBytes, 1);
    settings.set(Resource::ValueBytes, 9);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        assert_eq!(
            SqlValue::date(Date::new(2000, 1, 1).unwrap(), ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(
            descriptor(Type::Date, 10, 0, 1208)
                .decode(b"2000-01-01", ledger, work)
                .unwrap_err()
                .kind(),
            Error::Limit
        );
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
}

#[test]
fn temporal_components_and_value_views_never_format_secret_contents() {
    let date = Date::new(9876, 12, 31).unwrap();
    let time = Time::new(23, 59, 58).unwrap();
    let timestamp = Timestamp::new(date, time, vec![1, 2, 3, 4]).unwrap();
    assert_eq!(
        format!("{} {:?}", timestamp.date(), timestamp.date()),
        "Date { redacted } Date { redacted }"
    );
    assert_eq!(
        format!("{} {:?}", timestamp.time(), timestamp.time()),
        "Time { redacted } Time { redacted }"
    );
    assert_eq!(
        format!("{timestamp} {timestamp:?}"),
        "Timestamp { redacted } Timestamp { redacted }"
    );
    context(DatabaseLimits::default(), |ledger, work| {
        let value = SqlValue::timestamp(timestamp, ledger, work).unwrap();
        assert_eq!(
            format!("{value} {value:?}"),
            "SqlValue { redacted } SqlValue { redacted }"
        );
        assert_eq!(
            format!("{} {:?}", value.expose(), value.expose()),
            "ValueRef { redacted } ValueRef { redacted }"
        );
    });
    for source in [
        include_str!("../src/database/temporal.rs"),
        include_str!("../src/database/value.rs"),
    ] {
        for dependency in [
            "chrono::",
            "time::OffsetDateTime",
            "crate::program",
            "crate::client",
            "tokio::",
            "std::net",
            "std::process",
        ] {
            assert!(!source.contains(dependency));
        }
    }
}
