//! Independent numeric field fixtures do not use a SQL server, ACS, Program adapters, or float arithmetic.
use std::{mem::size_of, sync::Arc};
use ts5250_hostserver::{
    database::{
        error::DatabaseErrorKind as Kind,
        limits::{
            DatabaseLimits, ENTRY_BYTES, LEDGER_BYTES, OperationWork, Resource, RetainedLedger,
            WorkBudget,
        },
        value::{ScalarType, SqlValue, ValueDescriptor, ValueRef},
    },
    numeric::Decimal,
};

/// Each independent fixture has its own work domain but returned owners may outlive this helper.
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
/// Small retention domain with consistent wire/payload caps.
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
fn signed_big_endian_oracles_keep_unscaled_bits_and_metadata_scale() {
    for (kind, precision, scale, bytes, expected) in [
        (ScalarType::Signed16, 5, 0, &[0x80, 0][..], i16::MIN as i64),
        (
            ScalarType::Signed16,
            5,
            2,
            &[0x7F, 0xFF][..],
            i16::MAX as i64,
        ),
        (ScalarType::Signed16, 5, 2, &[0xCF, 0xC7][..], -12345),
        (
            ScalarType::Signed32,
            10,
            0,
            &[0x80, 0, 0, 0][..],
            i32::MIN as i64,
        ),
        (
            ScalarType::Signed32,
            10,
            0,
            &[0x7F, 0xFF, 0xFF, 0xFF][..],
            i32::MAX as i64,
        ),
        (ScalarType::Signed32, 10, 2, &[0, 0, 0x30, 0x39][..], 12345),
        (
            ScalarType::Signed64,
            19,
            0,
            &[0x80, 0, 0, 0, 0, 0, 0, 0][..],
            i64::MIN,
        ),
        (
            ScalarType::Signed64,
            19,
            0,
            &[0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF][..],
            i64::MAX,
        ),
        (ScalarType::Signed64, 19, 3, &[0xFF; 8][..], -1),
    ] {
        context(DatabaseLimits::default(), |ledger, work| {
            let descriptor = ValueDescriptor::new(kind, bytes.len(), precision, scale).unwrap();
            let value = descriptor.decode(bytes, ledger, work).unwrap();
            match value.expose() {
                ValueRef::I16 { unscaled, scale: s } => {
                    assert_eq!(i64::from(*unscaled), expected);
                    assert_eq!(s, scale);
                }
                ValueRef::I32 { unscaled, scale: s } => {
                    assert_eq!(i64::from(*unscaled), expected);
                    assert_eq!(s, scale);
                }
                ValueRef::I64 { unscaled, scale: s } => {
                    assert_eq!(*unscaled, expected);
                    assert_eq!(s, scale);
                }
                _ => panic!("integer fixture"),
            }
            let supplied = match kind {
                ScalarType::Signed16 => SqlValue::signed16(expected as i16, scale, ledger, work),
                ScalarType::Signed32 => SqlValue::signed32(expected as i32, scale, ledger, work),
                ScalarType::Signed64 => SqlValue::signed64(expected, scale, ledger, work),
                _ => unreachable!(),
            }
            .unwrap();
            for value in [&value, &supplied] {
                let mut out = [0xA5; 12];
                assert_eq!(descriptor.encoded_len(value, work).unwrap(), bytes.len());
                assert_eq!(
                    descriptor.encode_into(value, &mut out, work).unwrap(),
                    bytes.len()
                );
                assert_eq!(&out[..bytes.len()], bytes);
                assert!(out[bytes.len()..].iter().all(|&v| v == 0xA5));
            }
        });
    }
}

#[test]
fn float_oracles_preserve_payload_sign_and_infinity_without_float_operations() {
    for (bits, bytes) in [
        (0x7FA1_2345u32, [0x7F, 0xA1, 0x23, 0x45]),
        (0xFFC1_2345, [0xFF, 0xC1, 0x23, 0x45]),
        (0x8000_0000, [0x80, 0, 0, 0]),
        (0x7F80_0000, [0x7F, 0x80, 0, 0]),
        (0, [0; 4]),
    ] {
        context(DatabaseLimits::default(), |ledger, work| {
            let descriptor = ValueDescriptor::new(ScalarType::F32Bits, 4, 0, 0).unwrap();
            let value = descriptor.decode(&bytes, ledger, work).unwrap();
            assert!(matches!(value.expose(), ValueRef::F32Bits(actual) if *actual == bits));
            let input = SqlValue::f32_bits(bits, ledger, work).unwrap();
            let mut out = [0xCC; 7];
            descriptor.encode_into(&input, &mut out, work).unwrap();
            assert_eq!(&out[..4], bytes);
            assert_eq!(&out[4..], &[0xCC; 3]);
        });
    }
    for (bits, bytes) in [
        (
            0xFFF8_0000_0000_1234u64,
            [0xFF, 0xF8, 0, 0, 0, 0, 0x12, 0x34],
        ),
        (0x8000_0000_0000_0000, [0x80, 0, 0, 0, 0, 0, 0, 0]),
        (0x7FF0_0000_0000_0000, [0x7F, 0xF0, 0, 0, 0, 0, 0, 0]),
    ] {
        context(DatabaseLimits::default(), |ledger, work| {
            let descriptor = ValueDescriptor::new(ScalarType::F64Bits, 8, 0, 0).unwrap();
            let value = descriptor.decode(&bytes, ledger, work).unwrap();
            assert!(matches!(value.expose(), ValueRef::F64Bits(actual) if *actual == bits));
            let input = SqlValue::f64_bits(bits, ledger, work).unwrap();
            let mut out = [0xCC; 9];
            descriptor.encode_into(&input, &mut out, work).unwrap();
            assert_eq!(&out[..8], bytes);
            assert_eq!(out[8], 0xCC);
        });
    }
}

#[test]
fn decimal_wire_oracles_keep_exact_scale_sign_and_maximum_precision() {
    for (kind, bytes, expected_digits, negative, precision, scale) in [
        (
            ScalarType::Packed,
            &[0, 1, 0x23, 0x0D][..],
            &[0, 0, 1, 2, 3, 0][..],
            true,
            6,
            2,
        ),
        (
            ScalarType::Zoned,
            &[0x01, 0x72, 0xF3][..],
            &[1, 2, 3][..],
            false,
            3,
            1,
        ),
        (ScalarType::Packed, &[0x0B][..], &[0][..], true, 1, 1),
    ] {
        context(DatabaseLimits::default(), |ledger, work| {
            let descriptor = ValueDescriptor::new(kind, bytes.len(), precision, scale).unwrap();
            let value = descriptor.decode(bytes, ledger, work).unwrap();
            let ValueRef::Decimal(d) = value.expose() else {
                panic!("decimal fixture")
            };
            assert_eq!(d.expose_digits(), expected_digits);
            assert_eq!(i16::from(d.scale()), scale);
            assert_eq!(d.is_negative(), negative);
        });
    }
    context(DatabaseLimits::default(), |ledger, work| {
        let value =
            SqlValue::decimal(Decimal::parse("-12.3".to_owned()).unwrap(), ledger, work).unwrap();
        let descriptor = ValueDescriptor::new(ScalarType::Packed, 4, 6, 2).unwrap();
        let mut out = [0xCC; 6];
        descriptor.encode_into(&value, &mut out, work).unwrap();
        assert_eq!(out, [0, 1, 0x23, 0x0D, 0xCC, 0xCC]);
    });
    for (kind, width, byte, last) in [
        (ScalarType::Packed, 32, 0x99, 0x9D),
        (ScalarType::Zoned, 63, 0xF9, 0xD9),
    ] {
        context(DatabaseLimits::default(), |ledger, work| {
            let value =
                SqlValue::decimal(Decimal::new(true, vec![9; 63], 63).unwrap(), ledger, work)
                    .unwrap();
            let descriptor = ValueDescriptor::new(kind, width, 63, 63).unwrap();
            let mut out = vec![0xCC; width + 1];
            descriptor.encode_into(&value, &mut out, work).unwrap();
            assert!(out[..width - 1].iter().all(|&v| v == byte));
            assert_eq!(out[width - 1], last);
            assert_eq!(out[width], 0xCC);
            let decoded = descriptor.decode(&out[..width], ledger, work).unwrap();
            let ValueRef::Decimal(d) = decoded.expose() else {
                panic!("decimal fixture")
            };
            assert_eq!(d.expose_digits(), &[9; 63]);
            assert_eq!(d.scale(), 63);
        });
    }
}

#[test]
fn descriptor_type_scale_width_and_precision_fail_before_output_mutation() {
    for (kind, width, precision, scale) in [
        (ScalarType::Signed16, 3, 5, 0),
        (ScalarType::Signed32, 3, 10, 0),
        (ScalarType::Signed64, 7, 19, 0),
        (ScalarType::F32Bits, 8, 0, 0),
        (ScalarType::F64Bits, 4, 0, 0),
        (ScalarType::Packed, 2, 0, 0),
        (ScalarType::Packed, 33, 64, 0),
        (ScalarType::Zoned, 2, 2, 3),
        (ScalarType::Packed, 1, 2, 0),
    ] {
        assert!(ValueDescriptor::new(kind, width, precision, scale).is_err());
    }
    context(DatabaseLimits::default(), |ledger, work| {
        let descriptor = ValueDescriptor::new(ScalarType::Signed32, 4, 10, 2).unwrap();
        let mut out = [0xCC; 8];
        let wrong_scale = SqlValue::signed32(12345, 0, ledger, work).unwrap();
        assert_eq!(
            descriptor
                .encode_into(&wrong_scale, &mut out, work)
                .unwrap_err()
                .kind(),
            Kind::InvalidValue
        );
        let wrong_type = SqlValue::signed64(12345, 2, ledger, work).unwrap();
        assert_eq!(
            descriptor
                .encode_into(&wrong_type, &mut out, work)
                .unwrap_err()
                .kind(),
            Kind::InvalidValue
        );
        let correct = SqlValue::signed32(12345, 2, ledger, work).unwrap();
        assert_eq!(
            descriptor
                .encode_into(&correct, &mut out[..3], work)
                .unwrap_err()
                .kind(),
            Kind::OutputTooSmall
        );
        assert_eq!(out, [0xCC; 8]);
        for length in [0, 3, 5] {
            assert_eq!(
                descriptor
                    .decode(&[0; 8][..length], ledger, work)
                    .unwrap_err()
                    .kind(),
                Kind::InvalidLength
            );
        }
        let decimal = ValueDescriptor::new(ScalarType::Packed, 2, 2, 1).unwrap();
        for (text, expected) in [
            ("1.00", Kind::InvalidValue),
            ("123", Kind::PrecisionOverflow),
        ] {
            let value =
                SqlValue::decimal(Decimal::parse(text.to_owned()).unwrap(), ledger, work).unwrap();
            assert_eq!(
                decimal
                    .encode_into(&value, &mut out, work)
                    .unwrap_err()
                    .kind(),
                expected
            );
            assert_eq!(out, [0xCC; 8]);
        }
        for (bytes, expected) in [
            ([0x01, 0xAF], Kind::InvalidValue),
            ([0x11, 0x2F], Kind::PrecisionOverflow),
            ([0xA1, 0x2F], Kind::InvalidValue),
            ([0x01, 0x29], Kind::InvalidValue),
        ] {
            let before = ledger.used().unwrap();
            assert_eq!(
                decimal.decode(&bytes, ledger, work).unwrap_err().kind(),
                expected
            );
            assert_eq!(ledger.used().unwrap(), before);
        }
    });
}

#[test]
fn owned_capacity_inline_storage_and_raw_typed_lifetimes_are_independently_charged() {
    context(small_limits(), |ledger, work| {
        let mut digits = Vec::with_capacity(1024);
        digits.push(1);
        let decimal = Decimal::new(false, digits, 0).unwrap();
        assert_eq!(
            SqlValue::decimal(decimal, ledger, work).unwrap_err().kind(),
            Kind::Limit
        );
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
        let raw = ledger.bytes(vec![0, 0, 0x30, 0x39]).unwrap();
        let descriptor = ValueDescriptor::new(ScalarType::Signed32, 4, 10, 2).unwrap();
        let typed = Arc::new(
            descriptor
                .decode(raw.expose().expose(), ledger, work)
                .unwrap(),
        );
        assert_eq!(typed.retained_bytes(), size_of::<SqlValue>());
        let shared = typed.clone();
        let expected =
            LEDGER_BYTES + raw.charged_bytes() + typed.retained_bytes() as u64 + ENTRY_BYTES;
        assert_eq!(ledger.used().unwrap(), (expected, 2));
        drop(typed);
        assert_eq!(ledger.used().unwrap(), (expected, 2));
        drop(raw);
        assert_eq!(
            ledger.used().unwrap(),
            (
                LEDGER_BYTES + shared.retained_bytes() as u64 + ENTRY_BYTES,
                1
            )
        );
        drop(shared);
        assert_eq!(ledger.used().unwrap(), (LEDGER_BYTES, 0));
    });
    context(DatabaseLimits::default(), |ledger, work| {
        let mut digits = Vec::with_capacity(257);
        digits.extend_from_slice(&[1, 2, 3]);
        let actual = digits.capacity();
        let value =
            SqlValue::decimal(Decimal::new(false, digits, 1).unwrap(), ledger, work).unwrap();
        assert_eq!(value.retained_bytes(), size_of::<SqlValue>() + actual);
        assert_eq!(
            ledger.used().unwrap(),
            (
                LEDGER_BYTES + value.retained_bytes() as u64 + ENTRY_BYTES,
                1
            )
        );
    });
}

#[test]
fn work_and_retention_rejection_preserve_caller_output_and_release_failed_typed_owners() {
    let (value, descriptor) = context(DatabaseLimits::default(), |ledger, work| {
        (
            SqlValue::signed32(12345, 2, ledger, work).unwrap(),
            ValueDescriptor::new(ScalarType::Signed32, 4, 10, 2).unwrap(),
        )
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 8);
    context(DatabaseLimits::new(settings).unwrap(), |_ledger, work| {
        let mut out = [0xCC; 6];
        assert_eq!(
            descriptor
                .encode_into(&value, &mut out, work)
                .unwrap_err()
                .kind(),
            Kind::Limit
        );
        assert_eq!(out, [0xCC; 6]);
        assert_eq!(work.used(), (5, 0));
    });
    context(small_limits(), |ledger, work| {
        let occupied = ledger.allocate_bytes(300).unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            descriptor
                .decode(&[0, 0, 0x30, 0x39], ledger, work)
                .unwrap_err()
                .kind(),
            Kind::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
        drop(occupied);
        assert!(descriptor.decode(&[0, 0, 0x30, 0x39], ledger, work).is_ok());
    });
    let mut settings = DatabaseLimits::default().settings();
    settings.set(Resource::OperationWork, 32);
    context(DatabaseLimits::new(settings).unwrap(), |ledger, work| {
        let decimal = ValueDescriptor::new(ScalarType::Packed, 2, 3, 1).unwrap();
        let before = ledger.used().unwrap();
        assert_eq!(
            decimal
                .decode(&[0x12, 0x3D], ledger, work)
                .unwrap_err()
                .kind(),
            Kind::Limit
        );
        assert_eq!(ledger.used().unwrap(), before);
    });
}

#[test]
fn every_implicit_numeric_display_is_redacted_and_value_fields_are_sealed() {
    let owner = context(DatabaseLimits::default(), |ledger, work| {
        SqlValue::signed64(987654321, 4, ledger, work).unwrap()
    });
    assert_eq!(
        format!("{owner} {owner:?}"),
        "SqlValue { redacted } SqlValue { redacted }"
    );
    assert_eq!(
        format!("{} {:?}", owner.expose(), owner.expose()),
        "ValueRef { redacted } ValueRef { redacted }"
    );
    let source = include_str!("../src/database/value.rs");
    for dependency in [
        "crate::program",
        "crate::client",
        "tokio::",
        "std::net",
        "std::process",
    ] {
        assert!(!source.contains(dependency));
    }
}

#[test]
fn actual_metadata_shapes_use_opaque_integer_float_precision_and_exact_decimal_dimensions() {
    for (kind, width, precision, scale, wire) in [
        (ScalarType::Signed16, 2, 4, 0, &[0x7F, 0xFF][..]),
        (ScalarType::Signed32, 4, 9, 0, &[0x7F, 0xFF, 0xFF, 0xFF][..]),
        (
            ScalarType::Signed64,
            8,
            19,
            0,
            &[0x80, 0, 0, 0, 0, 0, 0, 0][..],
        ),
        (ScalarType::F32Bits, 4, 24, 0, &[0x7F, 0xA1, 0x23, 0x45][..]),
        (
            ScalarType::F64Bits,
            8,
            53,
            0,
            &[0x80, 0, 0, 0, 0, 0, 0, 0][..],
        ),
        (
            ScalarType::Packed,
            5,
            9,
            3,
            &[0x12, 0x34, 0x56, 0x78, 0x9D][..],
        ),
        (
            ScalarType::Zoned,
            9,
            9,
            3,
            &[0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xD9][..],
        ),
    ] {
        context(DatabaseLimits::default(), |ledger, work| {
            let descriptor = ValueDescriptor::new(kind, width, precision, scale).unwrap();
            assert_eq!(
                (
                    descriptor.scalar_type(),
                    descriptor.width(),
                    descriptor.precision(),
                    descriptor.scale()
                ),
                (kind, width, precision, scale)
            );
            let value = descriptor.decode(wire, ledger, work).unwrap();
            match value.expose() {
                ValueRef::I16 { unscaled, .. } => assert_eq!(*unscaled, 32767),
                ValueRef::I32 { unscaled, .. } => assert_eq!(*unscaled, i32::MAX),
                ValueRef::I64 { unscaled, .. } => assert_eq!(*unscaled, i64::MIN),
                ValueRef::F32Bits(bits) => assert_eq!(*bits, 0x7FA1_2345),
                ValueRef::F64Bits(bits) => assert_eq!(*bits, 0x8000_0000_0000_0000),
                ValueRef::Decimal(d) => {
                    assert_eq!(d.expose_digits(), &[1, 2, 3, 4, 5, 6, 7, 8, 9]);
                    assert_eq!(d.scale(), 3);
                    assert!(d.is_negative());
                }
                _ => panic!("numeric fixture"),
            }
            let mut out = [0xCC; 10];
            descriptor.encode_into(&value, &mut out, work).unwrap();
            assert_eq!(&out[..width], wire);
            assert!(out[width..].iter().all(|&v| v == 0xCC));
        });
    }
    context(DatabaseLimits::default(), |ledger, work| {
        // These synthetic metadata values test preservation, not host reachability.
        let descriptor = ValueDescriptor::new(ScalarType::Signed16, 2, i16::MAX, i16::MIN).unwrap();
        let value = descriptor.decode(&[0x7F, 0xFF], ledger, work).unwrap();
        assert!(
            matches!(value.expose(), ValueRef::I16 { unscaled, scale } if *unscaled == 32767 && scale == i16::MIN)
        );
        let mut out = [0; 2];
        descriptor.encode_into(&value, &mut out, work).unwrap();
        assert_eq!(out, [0x7F, 0xFF]);
        let descriptor = ValueDescriptor::new(ScalarType::F32Bits, 4, i16::MAX, 257).unwrap();
        let value = descriptor.decode(&[0x80, 0, 0, 0], ledger, work).unwrap();
        assert_eq!(
            (descriptor.precision(), descriptor.scale()),
            (i16::MAX, 257)
        );
        let mut out = [0; 4];
        descriptor.encode_into(&value, &mut out, work).unwrap();
        assert_eq!(out, [0x80, 0, 0, 0]);
        assert!(ValueDescriptor::new(ScalarType::Packed, 2, 257, 0).is_err());
        assert!(ValueDescriptor::new(ScalarType::Zoned, 3, 3, 257).is_err());
    });
}

#[test]
fn decimal_negative_zero_and_each_count_emit_traversal_consume_work() {
    context(DatabaseLimits::default(), |ledger, work| {
        let descriptor = ValueDescriptor::new(ScalarType::Packed, 3, 4, 4).unwrap();
        let value = descriptor.decode(&[0, 0, 0x0B], ledger, work).unwrap();
        let ValueRef::Decimal(decimal) = value.expose() else {
            panic!("decimal fixture")
        };
        assert!(decimal.is_negative());
        assert_eq!(decimal.expose_digits(), &[0; 4]);
        assert_eq!(decimal.scale(), 4);
        let before = work.used().0;
        descriptor.encoded_len(&value, work).unwrap();
        assert_eq!(work.used().0 - before, 4);
        let before = work.used().0;
        let mut out = [0xCC; 5];
        descriptor.encode_into(&value, &mut out, work).unwrap();
        assert_eq!(out, [0, 0, 0x0D, 0xCC, 0xCC]);
        // One count scan plus the kernel's two shape scans, fill, and declared-digit emission.
        assert_eq!(work.used().0 - before, 4 + 2 * 4 + 3 + 4);
    });
}

#[test]
fn signed_metadata_is_preserved_without_changing_numeric_wire_bits() {
    // Synthetic negative metadata is an admission oracle, not a claim that a host sent it.
    for (kind, wire, expected) in [
        (ScalarType::Signed16, &[0xCF, 0xC7][..], -12345),
        (ScalarType::Signed32, &[0, 0, 0x30, 0x39][..], 12345),
        (ScalarType::Signed64, &[0xFF; 8][..], -1),
    ] {
        for (precision, scale) in [(-1, -2), (i16::MIN, i16::MIN), (i16::MAX, -1)] {
            context(DatabaseLimits::default(), |ledger, work| {
                let descriptor = ValueDescriptor::new(kind, wire.len(), precision, scale).unwrap();
                assert_eq!(
                    (descriptor.precision(), descriptor.scale()),
                    (precision, scale)
                );
                let decoded = descriptor.decode(wire, ledger, work).unwrap();
                let supplied = match kind {
                    ScalarType::Signed16 => {
                        SqlValue::signed16(expected as i16, scale, ledger, work)
                    }
                    ScalarType::Signed32 => {
                        SqlValue::signed32(expected as i32, scale, ledger, work)
                    }
                    ScalarType::Signed64 => SqlValue::signed64(expected, scale, ledger, work),
                    _ => unreachable!(),
                }
                .unwrap();
                for value in [&decoded, &supplied] {
                    match value.expose() {
                        ValueRef::I16 {
                            unscaled,
                            scale: actual,
                        } => {
                            assert_eq!(i64::from(*unscaled), expected);
                            assert_eq!(actual, scale);
                        }
                        ValueRef::I32 {
                            unscaled,
                            scale: actual,
                        } => {
                            assert_eq!(i64::from(*unscaled), expected);
                            assert_eq!(actual, scale);
                        }
                        ValueRef::I64 {
                            unscaled,
                            scale: actual,
                        } => {
                            assert_eq!(*unscaled, expected);
                            assert_eq!(actual, scale);
                        }
                        _ => panic!("integer fixture"),
                    }
                    let mut out = [0xCC; 10];
                    descriptor.encode_into(value, &mut out, work).unwrap();
                    assert_eq!(&out[..wire.len()], wire);
                    assert!(out[wire.len()..].iter().all(|&v| v == 0xCC));
                }
            });
        }
    }
    for (kind, precision, scale, wire) in [
        (ScalarType::F32Bits, -1, -2, &[0x7F, 0xA1, 0x23, 0x45][..]),
        (
            ScalarType::F32Bits,
            i16::MIN,
            i16::MAX,
            &[0x80, 0, 0, 0][..],
        ),
        (
            ScalarType::F64Bits,
            -2,
            -1,
            &[0xFF, 0xF8, 0, 0, 0, 0, 0x12, 0x34][..],
        ),
        (
            ScalarType::F64Bits,
            i16::MAX,
            i16::MIN,
            &[0x80, 0, 0, 0, 0, 0, 0, 0][..],
        ),
    ] {
        context(DatabaseLimits::default(), |ledger, work| {
            let descriptor = ValueDescriptor::new(kind, wire.len(), precision, scale).unwrap();
            let value = descriptor.decode(wire, ledger, work).unwrap();
            assert_eq!(
                (descriptor.precision(), descriptor.scale()),
                (precision, scale)
            );
            let mut out = [0xCC; 10];
            descriptor.encode_into(&value, &mut out, work).unwrap();
            assert_eq!(&out[..wire.len()], wire);
            assert!(out[wire.len()..].iter().all(|&v| v == 0xCC));
        });
    }
    context(DatabaseLimits::default(), |ledger, work| {
        let descriptor = ValueDescriptor::new(ScalarType::Signed32, 4, 9, -1).unwrap();
        let wrong_scale = SqlValue::signed32(12345, 1, ledger, work).unwrap();
        let mut out = [0xCC; 5];
        assert_eq!(
            descriptor
                .encode_into(&wrong_scale, &mut out, work)
                .unwrap_err()
                .kind(),
            Kind::InvalidValue
        );
        assert_eq!(out, [0xCC; 5]);
    });
    for kind in [ScalarType::Packed, ScalarType::Zoned] {
        for (precision, scale) in [(-1, 0), (i16::MIN, 0), (3, -1), (3, -2), (3, i16::MIN)] {
            let width = if kind == ScalarType::Packed { 2 } else { 3 };
            assert_eq!(
                ValueDescriptor::new(kind, width, precision, scale)
                    .unwrap_err()
                    .kind(),
                Kind::InvalidValue
            );
        }
    }
}
