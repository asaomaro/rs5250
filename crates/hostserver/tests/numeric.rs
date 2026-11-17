//! Independent synthetic bytes exercise the shared owner directly, without a Program budget or Source runtime.
use ts5250_hostserver::{
    numeric::{Decimal, DecimalType, NumericError},
    program::error::{ErrorKind, ProgramError},
};

#[test]
fn exact_wire_oracles_cover_padding_scale_and_negative_zero() {
    for (text, digits, scale, packed, zoned) in [
        (
            "-12.3",
            6,
            2,
            &[0x00, 0x01, 0x23, 0x0D][..],
            &[0xF0, 0xF0, 0xF1, 0xF2, 0xF3, 0xD0][..],
        ),
        (".12", 3, 3, &[0x12, 0x0F][..], &[0xF1, 0xF2, 0xF0][..]),
        ("000.1", 2, 1, &[0x00, 0x1F][..], &[0xF0, 0xF1][..]),
        ("-0", 1, 1, &[0x0D][..], &[0xD0][..]),
        (
            "-0.00",
            4,
            4,
            &[0x00, 0x00, 0x0D][..],
            &[0xF0, 0xF0, 0xF0, 0xD0][..],
        ),
    ] {
        let value = Decimal::parse(text.to_owned()).unwrap();
        for (kind, expected) in [
            (DecimalType::Packed { digits, scale }, packed),
            (DecimalType::Zoned { digits, scale }, zoned),
        ] {
            let mut wire = [0xA5; 64];
            assert_eq!(kind.encoded_len(&value), Ok(expected.len()));
            assert_eq!(kind.encode_into(&value, &mut wire), Ok(expected.len()));
            assert_eq!(&wire[..expected.len()], expected);
            assert!(wire[expected.len()..].iter().all(|&v| v == 0xA5));
            let mut numeric_digits = [0xA5; 64];
            assert_eq!(kind.decoded_len(expected), Ok(usize::from(digits)));
            assert_eq!(
                kind.decode_into(expected, &mut numeric_digits),
                Ok(text.starts_with('-'))
            );
            let expected_digits: Vec<_> = zoned.iter().map(|v| v & 15).collect();
            assert_eq!(&numeric_digits[..usize::from(digits)], expected_digits);
            assert!(
                numeric_digits[usize::from(digits)..]
                    .iter()
                    .all(|&v| v == 0xA5)
            );
        }
    }
    let maximum = Decimal::new(true, vec![9; 63], 63).unwrap();
    for (kind, mut expected) in [
        (
            DecimalType::Packed {
                digits: 63,
                scale: 63,
            },
            vec![0x99; 32],
        ),
        (
            DecimalType::Zoned {
                digits: 63,
                scale: 63,
            },
            vec![0xF9; 63],
        ),
    ] {
        *expected.last_mut().unwrap() = if expected.len() == 32 { 0x9D } else { 0xD9 };
        let mut wire = [0; 63];
        let len = kind.encode_into(&maximum, &mut wire).unwrap();
        assert_eq!(&wire[..len], expected);
    }
}

#[test]
fn signs_unused_nibbles_and_nonterminal_zones_have_distinct_boundaries() {
    for sign in 0..16 {
        for (kind, wire) in [
            (
                DecimalType::Packed {
                    digits: 3,
                    scale: 1,
                },
                [0x12, 0x30 | sign],
            ),
            (
                DecimalType::Zoned {
                    digits: 2,
                    scale: 1,
                },
                [0x71, (sign << 4) | 2],
            ),
        ] {
            let mut out = [0xCC; 4];
            let result = kind.decode_into(&wire, &mut out);
            if sign >= 10 {
                assert_eq!(result, Ok(sign == 11 || sign == 13));
            } else {
                assert_eq!(result, Err(NumericError::InvalidDecimal));
                assert_eq!(out, [0xCC; 4]);
            }
        }
    }
    for prefix in 0..16 {
        let kind = DecimalType::Packed {
            digits: 2,
            scale: 0,
        };
        let expected = match prefix {
            0 => Ok(2),
            1..=9 => Err(NumericError::PrecisionOverflow),
            _ => Err(NumericError::InvalidDecimal),
        };
        assert_eq!(kind.decoded_len(&[(prefix << 4) | 1, 0x2F]), expected);
        let zoned = DecimalType::Zoned {
            digits: 2,
            scale: 0,
        };
        let mut out = [0; 2];
        assert_eq!(
            zoned.decode_into(&[(prefix << 4) | 1, 0xD2], &mut out),
            Ok(true)
        );
        assert_eq!(out, [1, 2]);
    }
}

#[test]
fn full_validation_precedes_both_output_writes() {
    for (kind, valid, invalid) in [
        (
            DecimalType::Packed {
                digits: 3,
                scale: 1,
            },
            &[0x12, 0x3F][..],
            &[0x12, 0xAF][..],
        ),
        (
            DecimalType::Zoned {
                digits: 3,
                scale: 1,
            },
            &[0xF1, 0xF2, 0xF3][..],
            &[0xF1, 0xFA, 0xF3][..],
        ),
    ] {
        let mut out = [0xCC; 8];
        assert_eq!(
            kind.decode_into(invalid, &mut out),
            Err(NumericError::InvalidDecimal)
        );
        assert_eq!(out, [0xCC; 8]);
        assert_eq!(
            kind.decode_into(&valid[..1], &mut out),
            Err(NumericError::InvalidWidth)
        );
        assert_eq!(out, [0xCC; 8]);
        assert_eq!(
            kind.decode_into(valid, &mut out[..2]),
            Err(NumericError::OutputTooSmall)
        );
        assert_eq!(out, [0xCC; 8]);
        for (text, expected) in [
            ("1234", NumericError::PrecisionOverflow),
            ("1.00", NumericError::InvalidDecimal),
        ] {
            let value = Decimal::parse(text.to_owned()).unwrap();
            assert_eq!(kind.encode_into(&value, &mut out), Err(expected));
            assert_eq!(out, [0xCC; 8]);
        }
        let value = Decimal::parse("1".to_owned()).unwrap();
        assert_eq!(
            kind.encode_into(&value, &mut out[..1]),
            Err(NumericError::OutputTooSmall)
        );
        assert_eq!(out, [0xCC; 8]);
    }
}

#[test]
fn owned_syntax_dimensions_and_closed_error_adapter_keep_their_meaning() {
    for text in [
        "", "-", "+1", " 1", "1 ", "1e2", "1.", "1..2", "--1", "１２",
    ] {
        assert_eq!(
            Decimal::parse(text.to_owned()).unwrap_err(),
            NumericError::InvalidDecimal
        );
    }
    for text in [".1", "-.1", "-0.00", "0001"] {
        assert!(Decimal::parse(text.to_owned()).is_ok());
    }
    for digits in 0..=255 {
        for scale in [0, 1, 63, 64, 255] {
            for kind in [
                DecimalType::Packed { digits, scale },
                DecimalType::Zoned { digits, scale },
            ] {
                assert_eq!(
                    kind.width().is_ok(),
                    (1..=63).contains(&digits) && scale <= digits
                );
            }
        }
    }
    for (numeric, program) in [
        (NumericError::InvalidDecimal, ErrorKind::InvalidDecimal),
        (
            NumericError::PrecisionOverflow,
            ErrorKind::PrecisionOverflow,
        ),
        (NumericError::InvalidWidth, ErrorKind::InvalidWidth),
        (NumericError::OutputTooSmall, ErrorKind::OutputTooSmall),
        (NumericError::Overflow, ErrorKind::Overflow),
        (NumericError::AllocationFailed, ErrorKind::AllocationFailed),
    ] {
        assert_eq!(ProgramError::from(numeric).kind(), program);
        assert_eq!(numeric.to_string(), program.code());
        assert!(std::error::Error::source(&numeric).is_none());
    }
    let value = Decimal::parse("-987654321.00".to_owned()).unwrap();
    assert_eq!(
        format!("{value} {value:?}"),
        "Decimal { redacted } Decimal { redacted }"
    );
}
