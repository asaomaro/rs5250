use serde_json::Value as Json;
use ts5250_hostserver::{
    numeric::Decimal,
    program::{
        HostCapabilities, Parameter, PassMode,
        error::ErrorKind,
        limits::{Budget, ProgramLimits, Resource},
        names::{
            CommandName, Library, ObjectName, ProcedureName, ProgramName, QualifiedObject,
            ServiceProgramName,
        },
        values::{Padding, Value, ValueType},
    },
    secret::SecretBytes,
};

/// Decode only public synthetic fixture notation; never print an encoded value on failure.
fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}
/// Each independent conversion starts a separate call budget.
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
/// Retain exact dimensions from the independently observed decimal row.
fn decimal_type(row: &Json) -> ValueType {
    let digits = row["digits"].as_u64().unwrap() as u8;
    let scale = row["scale"].as_u64().unwrap() as u8;
    if row["packed"].as_bool().unwrap() {
        ValueType::Packed { digits, scale }
    } else {
        ValueType::Zoned { digits, scale }
    }
}

#[test]
fn every_limit_is_lower_only_and_charged_without_partial_admission() {
    use Resource::*;
    for (resource, cap) in [
        (FrameBytes, 16 << 20),
        (ArgumentBytes, 8 << 20),
        (TotalBytes, 16 << 20),
        (Arguments, 255),
        (Messages, 256),
        (MessageFields, 64),
        (XmlBytes, 1 << 20),
        (XmlNodes, 8192),
        (XmlDepth, 32),
        (XmlAttributes, 64),
        (ExpandedValueBytes, 4 << 20),
        (ArrayElements, 65536),
        (ReferenceEdges, 32768),
        (CommandUnits, 32702),
    ] {
        assert_eq!(ProgramLimits::default().get(resource), cap);
        assert_eq!(
            ProgramLimits::default()
                .with_limit(resource, cap + 1)
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidLimit
        );
        let limits = ProgramLimits::default().with_limit(resource, 2).unwrap();
        assert!(limits.with_limit(resource, 3).is_err());
        let mut b = Budget::new(limits);
        b.charge(resource, 2).unwrap();
        assert!(b.charge(resource, 1).is_err());
        assert_eq!(b.used(resource), 2);
        assert_eq!(
            b.charge(resource, usize::MAX).unwrap_err().kind(),
            ErrorKind::Overflow
        );
        let mut zero = Budget::new(ProgramLimits::default().with_limit(resource, 0).unwrap());
        assert!(zero.charge(resource, 0).is_ok());
        assert!(zero.charge(resource, 1).is_err());
    }
}

#[test]
fn exact_object_names_keep_purpose_and_redact_all_qualified_components() {
    for valid in ["A", "A_09", "$LIB", "#OBJ", "@NAME", "ABCDEFGHIJ"] {
        assert!(ObjectName::new(valid).is_ok());
    }
    for invalid in [
        "",
        "a",
        " A",
        "A ",
        "1A",
        "_A",
        "ABCDEFGHIJK",
        "É",
        "A/B",
        "A\0",
    ] {
        assert_eq!(
            ObjectName::new(invalid).unwrap_err().kind(),
            ErrorKind::InvalidName
        );
    }
    let name = ObjectName::new("CANARY").unwrap();
    assert_eq!(name.expose(), "CANARY");
    let p = ProgramName::new(QualifiedObject::new(
        Library::Name(name),
        ObjectName::new("OBJ").unwrap(),
    ));
    assert!(!format!("{p:?} {p}").contains("CANARY"));
    let s = ServiceProgramName::new(QualifiedObject::new(
        Library::LibraryList,
        ObjectName::new("SVC").unwrap(),
    ));
    let c = CommandName::new(QualifiedObject::new(
        Library::Current,
        ObjectName::new("CMD").unwrap(),
    ));
    assert_eq!(s.object().name().expose(), "SVC");
    assert_eq!(c.object().name().expose(), "CMD");
}

#[test]
fn procedure_is_strict_terminated_bounded_and_has_no_embedded_encoded_nul() {
    let p = ProcedureName::new("AB", 37, &mut budget()).unwrap();
    assert!(p.expose() == [0xC1, 0xC2, 0]);
    assert_eq!(p.ccsid(), 37);
    assert!(ProcedureName::new(&"A".repeat(255), 1208, &mut budget()).is_ok());
    for (name, ccsid) in [("", 37), ("A\0B", 37), ("A", 1200), ("😀", 37)] {
        assert!(ProcedureName::new(name, ccsid, &mut budget()).is_err());
    }
    assert_eq!(
        ProcedureName::new(&"A".repeat(256), 1208, &mut budget())
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidProcedure
    );
    assert_eq!(
        ProcedureName::new("A", 65535, &mut budget())
            .unwrap_err()
            .kind(),
        ErrorKind::UnsupportedCcsid
    );
    let mut b = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, 2)
            .unwrap(),
    );
    assert!(ProcedureName::new("A", 37, &mut b).is_ok());
    assert!(ProcedureName::new("A", 37, &mut b).is_err());
    assert!(!format!("{p:?} {p}").contains("AB"));
}

#[test]
fn capabilities_use_distinct_signed_vrm_thresholds_and_null_level() {
    for (version, program, service) in [
        (0, 35, 7),
        (0x700FF, 35, 7),
        (0x70100, 255, 7),
        (0x70200, 255, 7),
        (0x70201, 255, 248),
        (0x80000000, 35, 7),
        (u32::MAX, 35, 7),
    ] {
        let c = HostCapabilities {
            version,
            data_stream_level: 6,
            job_ccsid: 37,
        };
        assert_eq!(c.program_arguments(), program);
        assert_eq!(c.service_arguments(), service);
    }
    let mut c = HostCapabilities {
        version: 0x70500,
        data_stream_level: 5,
        job_ccsid: 37,
    };
    assert_eq!(
        c.validate_parameters(&[Parameter::Null], None, &ProgramLimits::default())
            .unwrap_err()
            .kind(),
        ErrorKind::UnsupportedCapability
    );
    c.data_stream_level = 6;
    assert!(
        c.validate_parameters(&[Parameter::Null], None, &ProgramLimits::default())
            .is_ok()
    );
    let parameters: Vec<_> = (0..255)
        .map(|_| Parameter::input(SecretBytes::new(Vec::new())))
        .collect();
    assert!(
        c.validate_parameters(&parameters, None, &ProgramLimits::default())
            .is_ok()
    );
    assert!(
        c.validate_parameters(
            &parameters,
            Some(&[PassMode::Reference; 255]),
            &ProgramLimits::default()
        )
        .is_err()
    );
}

#[test]
fn parameter_usage_and_value32_are_validated_before_request_planning() {
    assert!(Parameter::output(0).is_err());
    assert!(Parameter::input_output(SecretBytes::new(vec![]), 0).is_err());
    let c = HostCapabilities {
        version: 0x70500,
        data_stream_level: 6,
        job_ccsid: 37,
    };
    let l = ProgramLimits::default();
    let p = [Parameter::input(SecretBytes::new(vec![1, 2, 3, 4]))];
    assert!(
        c.validate_parameters(&p, Some(&[PassMode::Value32]), &l)
            .is_ok()
    );
    for p in [
        Parameter::input(SecretBytes::new(vec![0; 3])),
        Parameter::output(4).unwrap(),
        Parameter::input_output(SecretBytes::new(vec![0; 4]), 4).unwrap(),
        Parameter::Null,
    ] {
        assert_eq!(
            c.validate_parameters(&[p], Some(&[PassMode::Value32]), &l)
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidPassMode
        );
    }
    let p: Vec<_> = (0..8)
        .map(|_| Parameter::input(SecretBytes::new(vec![0; 4])))
        .collect();
    let mut modes = [PassMode::Reference; 8];
    modes[7] = PassMode::Value32;
    assert!(c.validate_parameters(&p, Some(&modes), &l).is_err());
    assert!(
        c.validate_parameters(&p, Some(&[PassMode::Reference; 8]), &l)
            .is_ok()
    );
    assert!(c.validate_parameters(&p, Some(&[]), &l).is_err());
    assert!(
        c.validate_parameters(&[Parameter::Output { capacity: 0 }], None, &l)
            .is_err()
    );
    assert!(
        c.validate_parameters(
            &[
                Parameter::output(8 << 20).unwrap(),
                Parameter::output(8 << 20).unwrap()
            ],
            None,
            &l
        )
        .is_ok()
    );
    assert!(
        c.validate_parameters(&[Parameter::output((8 << 20) + 1).unwrap()], None, &l)
            .is_err()
    );
}

#[test]
fn decimal_observed_values_signs_and_exact_scale_are_independent_targets() {
    let facts: Json = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261116-native-hostserver-program/research/program-value-facts.json"
    ))
    .unwrap();
    for (i, row) in facts["observations"]["decimals"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let kind = decimal_type(row);
        let value = Value::Decimal(
            Decimal::parse(row["synthetic_value"].as_str().unwrap().to_owned()).unwrap(),
        );
        let mut out = [0xAA; 64];
        let actual = kind.encode_into(&value, &mut out, &ProgramLimits::default());
        if row["accepted"] == true {
            let n = actual.expect("observed admissible decimal");
            let expected = hex(row["wire"].as_str().unwrap());
            assert!(out[..n] == expected, "decimal row {i}");
            let decoded = kind.decode(&expected, &mut budget()).unwrap();
            let encoded = kind.encode_owned(&decoded, &mut budget()).unwrap();
            assert!(encoded.expose() == expected, "decimal decode row {i}");
        } else {
            assert!(actual.is_err(), "decimal rejection row {i}");
            assert!(out.iter().all(|&b| b == 0xAA));
        }
    }
    for (i, row) in facts["observations"]["signs"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let packed = row["packed"].as_bool().unwrap();
        let sign = row["sign"].as_u64().unwrap() as u8;
        let (kind, wire) = if packed {
            (
                ValueType::Packed {
                    digits: 1,
                    scale: 0,
                },
                vec![0x10 | sign],
            )
        } else {
            (
                ValueType::Zoned {
                    digits: 1,
                    scale: 0,
                },
                vec![(sign << 4) | 1],
            )
        };
        let result = kind.decode(&wire, &mut budget());
        assert_eq!(
            result.is_ok(),
            row["accepted"].as_bool().unwrap(),
            "sign row {i}"
        );
        if let Ok(Value::Decimal(ref d)) = result {
            assert!(d.expose_digits() == [1]);
            assert_eq!(d.is_negative(), sign == 11 || sign == 13);
        }
    }
}

#[test]
fn decimal_precision63_zero_upscale_and_malformed_are_exact() {
    for kind in [
        ValueType::Packed {
            digits: 63,
            scale: 0,
        },
        ValueType::Zoned {
            digits: 63,
            scale: 0,
        },
    ] {
        let value = Value::Decimal(Decimal::parse("9".repeat(63)).unwrap());
        let wire = kind.encode_owned(&value, &mut budget()).unwrap();
        let decoded = kind.decode(wire.expose(), &mut budget()).unwrap();
        if let Value::Decimal(ref d) = decoded {
            assert!(d.expose_digits().iter().all(|&n| n == 9));
            assert_eq!(d.expose_digits().len(), 63);
        } else {
            panic!("decimal type")
        }
    }
    for digits in [1, 63] {
        for kind in [
            ValueType::Packed {
                digits,
                scale: digits,
            },
            ValueType::Zoned {
                digits,
                scale: digits,
            },
        ] {
            let zero = Value::Decimal(Decimal::parse("0".into()).unwrap());
            assert!(kind.encode_owned(&zero, &mut budget()).is_ok());
        }
    }
    for invalid in ["", "-", "+1", " 1", "1 ", "1e2", "1.", "1..2"] {
        assert!(Decimal::parse(invalid.to_owned()).is_err());
    }
    assert!(Decimal::new(false, vec![10], 0).is_err());
    assert!(Decimal::new(false, vec![1], 2).is_err());
    for kind in [
        ValueType::Packed {
            digits: 0,
            scale: 0,
        },
        ValueType::Zoned {
            digits: 64,
            scale: 0,
        },
        ValueType::Packed {
            digits: 2,
            scale: 3,
        },
    ] {
        assert!(kind.width().is_err());
    }
    let k = ValueType::Packed {
        digits: 2,
        scale: 0,
    };
    for bytes in [&[0x1A, 0x2F][..], &[0x00][..], &[0x01, 0x2F, 0][..]] {
        assert!(k.decode(bytes, &mut budget()).is_err());
    }
    assert!(
        ValueType::Zoned {
            digits: 2,
            scale: 0
        }
        .decode(&[0xFA, 0xF2], &mut budget())
        .is_err()
    );
}

#[test]
fn nonterminal_zones_and_packed_precision_use_observed_independent_edges() {
    let f:Json=serde_json::from_str(include_str!("../../../.aidev/works/20261116-native-hostserver-program/01-pure-program/verification/t2-decimal-edge-source.json")).unwrap();
    for row in f["observations"]["zoned_prefix_zones"].as_array().unwrap() {
        assert_eq!(row["accepted"], true);
        let zone = row["zone"].as_u64().unwrap() as u8;
        let v = ValueType::Zoned {
            digits: 2,
            scale: 0,
        }
        .decode(&[(zone << 4) | 1, 0xF2], &mut budget())
        .unwrap();
        if let Value::Decimal(ref d) = v {
            assert!(d.expose_digits() == [1, 2]);
        }
    }
    for row in f["observations"]["packed_even_prefix"].as_array().unwrap() {
        let prefix = row["prefix"].as_u64().unwrap() as u8;
        let v = ValueType::Packed {
            digits: 2,
            scale: 0,
        }
        .decode(&[(prefix << 4) | 1, 0x2F], &mut budget());
        assert_eq!(v.is_ok(), prefix == 0);
        if prefix != 0 {
            assert_eq!(
                v.unwrap_err().kind(),
                if prefix > 9 {
                    ErrorKind::InvalidDecimal
                } else {
                    ErrorKind::PrecisionOverflow
                }
            );
        }
    }
}

#[test]
fn binary_observed_edges_are_big_endian_and_nan_payloads_are_preserved() {
    let f:Json=serde_json::from_str(include_str!("../../../.aidev/works/20261116-native-hostserver-program/01-pure-program/verification/t2-binary-edge-source.json")).unwrap();
    for row in f["observations"]["integers"].as_array().unwrap() {
        let v = row["signed_value"]
            .as_str()
            .unwrap()
            .parse::<i64>()
            .unwrap();
        let (kind, value) = match row["width"].as_u64().unwrap() {
            2 => (ValueType::I16, Value::I16(v as i16)),
            4 => (ValueType::I32, Value::I32(v as i32)),
            8 => (ValueType::I64, Value::I64(v)),
            _ => unreachable!(),
        };
        let wire = kind.encode_owned(&value, &mut budget()).unwrap();
        assert!(wire.expose() == hex(row["wire"].as_str().unwrap()));
        let decoded = kind.decode(wire.expose(), &mut budget()).unwrap();
        assert!(kind.encode_owned(&decoded, &mut budget()).unwrap().expose() == wire.expose());
    }
    for row in f["observations"]["float64"].as_array().unwrap() {
        let bits = row["synthetic_bits"]
            .as_str()
            .unwrap()
            .parse::<u64>()
            .unwrap();
        let kind = ValueType::F64Bits;
        let wire = kind
            .encode_owned(&Value::F64Bits(bits), &mut budget())
            .unwrap();
        assert!(wire.expose() == bits.to_be_bytes());
        let source = hex(row["wire"].as_str().unwrap());
        let nan = bits & 0x7FF0000000000000 == 0x7FF0000000000000 && bits & 0xFFFFFFFFFFFFF != 0;
        if nan {
            assert!(source != wire.expose());
        } else {
            assert!(source == wire.expose());
        }
        if let Value::F64Bits(actual) = &kind.decode(wire.expose(), &mut budget()).unwrap() {
            assert_eq!(*actual, bits);
        }
    }
    let f: Json = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261116-native-hostserver-program/research/program-value-facts.json"
    ))
    .unwrap();
    for row in f["observations"]["float32"].as_array().unwrap() {
        let bits = row["synthetic_bits"].as_u64().unwrap() as u32;
        let wire = ValueType::F32Bits
            .encode_owned(&Value::F32Bits(bits), &mut budget())
            .unwrap();
        assert!(wire.expose() == bits.to_be_bytes());
        let source = hex(row["wire"].as_str().unwrap());
        let nan = bits & 0x7F800000 == 0x7F800000 && bits & 0x7FFFFF != 0;
        if nan {
            assert!(source != wire.expose());
        } else {
            assert!(source == wire.expose());
        }
        if let Value::F32Bits(actual) = &ValueType::F32Bits
            .decode(wire.expose(), &mut budget())
            .unwrap()
        {
            assert_eq!(*actual, bits);
        }
    }
    for (k, v, b) in [
        (ValueType::U16, Value::U16(u16::MAX), vec![255; 2]),
        (ValueType::U32, Value::U32(u32::MAX), vec![255; 4]),
        (ValueType::U64, Value::U64(u64::MAX), vec![255; 8]),
    ] {
        assert!(k.encode_owned(&v, &mut budget()).unwrap().expose() == b);
    }
}

#[test]
fn strict_fixed_text_has_explicit_padding_and_no_hidden_normalization() {
    let l = ProgramLimits::default();
    for (ccsid, text, expected) in [
        (37, "A", vec![0xC1, 0x40, 0x40]),
        (1208, "é", vec![0xC3, 0xA9, 0x20]),
        (1200, "A", vec![0, 65, 0, 32]),
    ] {
        let kind = ValueType::Text {
            ccsid,
            width: expected.len(),
            padding: Padding::Space,
        };
        let v = Value::text(text.into());
        let encoded = kind.encode_owned(&v, &mut budget()).unwrap();
        assert!(encoded.expose() == expected);
        if let Value::Text(ref t) = kind.decode(encoded.expose(), &mut budget()).unwrap() {
            assert!(t.starts_with(text));
            assert!(t.ends_with(' '));
        }
    }
    let kind = ValueType::Text {
        ccsid: 1208,
        width: 3,
        padding: Padding::Zero,
    };
    let wire = kind
        .encode_owned(&Value::text("A".into()), &mut budget())
        .unwrap();
    assert!(wire.expose() == [65, 0, 0]);
    if let Value::Text(ref s) = kind.decode(wire.expose(), &mut budget()).unwrap() {
        assert!(s.as_bytes() == [65, 0, 0]);
    }
    let kind = ValueType::Text {
        ccsid: 1200,
        width: 3,
        padding: Padding::Zero,
    };
    assert!(
        kind.encode_owned(&Value::text("A".into()), &mut budget())
            .is_err()
    );
    for text in ["\u{FEFF}\u{85}😀", "\0"] {
        let kind = ValueType::Text {
            ccsid: 1200,
            width: text.encode_utf16().count() * 2,
            padding: Padding::Exact,
        };
        let wire = kind
            .encode_owned(&Value::text(text.into()), &mut budget())
            .unwrap();
        if let Value::Text(ref s) = kind.decode(wire.expose(), &mut budget()).unwrap() {
            assert!(s.as_str() == text);
        }
    }
    let kind = ValueType::Text {
        ccsid: 939,
        width: 4,
        padding: Padding::Exact,
    };
    assert!(
        kind.encode_owned(&Value::text("一".into()), &mut budget())
            .is_ok()
    );
    assert!(kind.decode(&[14, 0x45, 0x41, 0], &mut budget()).is_err());
    let mut out = [0x55; 4];
    assert!(
        ValueType::Text {
            ccsid: 37,
            width: 4,
            padding: Padding::Space
        }
        .encode_into(&Value::text("😀".into()), &mut out, &l)
        .is_err()
    );
    assert!(out == [0x55; 4]);
}

#[test]
fn emission_failures_preserve_entire_output_and_allocation_is_preflighted() {
    let l = ProgramLimits::default();
    let kind = ValueType::U32;
    let v = Value::U32(0x12345678);
    let mut short = [0xAB; 3];
    assert_eq!(
        kind.encode_into(&v, &mut short, &l).unwrap_err().kind(),
        ErrorKind::OutputTooSmall
    );
    assert!(short == [0xAB; 3]);
    let mut out = [0xAB; 8];
    assert!(kind.encode_into(&Value::I32(1), &mut out, &l).is_err());
    assert!(out == [0xAB; 8]);
    assert_eq!(kind.encode_into(&v, &mut out, &l).unwrap(), 4);
    assert!(out[..4] == [0x12, 0x34, 0x56, 0x78]);
    assert!(out[4..] == [0xAB; 4]);
    let mut b = Budget::new(l.with_limit(Resource::TotalBytes, 4).unwrap());
    assert!(kind.encode_owned(&v, &mut b).is_ok());
    assert_eq!(
        kind.encode_owned(&v, &mut b).unwrap_err().kind(),
        ErrorKind::Limit
    );
    assert_eq!(b.used(Resource::TotalBytes), 4);
    assert!(
        ValueType::RawBytes { width: 2 }
            .decode(&[1], &mut budget())
            .is_err()
    );
    assert!(
        ValueType::Text {
            ccsid: 1208,
            width: 1,
            padding: Padding::Exact
        }
        .decode(&[255], &mut budget())
        .is_err()
    );
}

#[test]
fn secret_values_and_fixed_errors_never_format_contents() {
    let v = Value::text("SYNTHETIC_CANARY".into());
    let d = Decimal::parse("123456789".into()).unwrap();
    let p = Parameter::input(SecretBytes::new(b"SYNTHETIC_CANARY".to_vec()));
    for display in [
        format!("{v:?} {v}"),
        format!("{d:?} {d}"),
        format!("{p:?} {p}"),
    ] {
        assert!(!display.contains("SYNTHETIC_CANARY"));
        assert!(!display.contains("123456789"));
    }
    let e = ValueType::U16
        .encoded_len(&v, &ProgramLimits::default())
        .unwrap_err();
    assert_eq!(e.to_string(), "invalid_value");
    assert!(std::error::Error::source(&e).is_none());
}

#[test]
fn exact_dimensions_and_strict_boundaries_reject_without_publishing_partial_values() {
    for (kind, width) in [
        (ValueType::I16, 2),
        (ValueType::I32, 4),
        (ValueType::I64, 8),
        (ValueType::U16, 2),
        (ValueType::U32, 4),
        (ValueType::U64, 8),
        (ValueType::F32Bits, 4),
        (ValueType::F64Bits, 8),
        (
            ValueType::Packed {
                digits: 7,
                scale: 2,
            },
            4,
        ),
        (
            ValueType::Zoned {
                digits: 7,
                scale: 2,
            },
            7,
        ),
    ] {
        for n in 0..width {
            assert_eq!(
                kind.decode(&vec![0; n], &mut budget()).unwrap_err().kind(),
                ErrorKind::InvalidWidth
            );
        }
        assert_eq!(
            kind.decode(&vec![0; width + 1], &mut budget())
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidWidth
        );
    }
    for (ccsid, bytes) in [
        (1200, vec![0xD8, 0]),
        (1208, vec![0xF0, 0x90]),
        (939, vec![14, 0x45, 0x41]),
        (939, vec![14, 0x45, 15]),
    ] {
        assert!(
            ValueType::Text {
                ccsid,
                width: bytes.len(),
                padding: Padding::Exact
            }
            .decode(&bytes, &mut budget())
            .is_err()
        );
    }
    for ccsid in [939, 5035, 1399] {
        let text = Value::text("一\u{F}".into());
        let kind = ValueType::Text {
            ccsid,
            width: 5,
            padding: Padding::Exact,
        };
        let wire = kind.encode_owned(&text, &mut budget()).unwrap();
        if let Value::Text(ref value) = kind.decode(wire.expose(), &mut budget()).unwrap() {
            assert!(value.as_str() == "一\u{F}");
        }
    }
    let mut out = [0xCC; 8];
    let kind = ValueType::Packed {
        digits: 2,
        scale: 0,
    };
    let over = Value::Decimal(Decimal::parse("123".into()).unwrap());
    assert_eq!(
        kind.encode_into(&over, &mut out, &ProgramLimits::default())
            .unwrap_err()
            .kind(),
        ErrorKind::PrecisionOverflow
    );
    assert!(out == [0xCC; 8]);
    let over_scale = Value::Decimal(Decimal::parse("1.00".into()).unwrap());
    assert_eq!(
        ValueType::Zoned {
            digits: 3,
            scale: 1
        }
        .encode_into(&over_scale, &mut out, &ProgramLimits::default())
        .unwrap_err()
        .kind(),
        ErrorKind::InvalidDecimal
    );
    assert!(out == [0xCC; 8]);
}
