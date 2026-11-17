//! Independent synthetic value observations: 20261116-native-hostserver-program/04-pcml T3.
use ts5250_hostserver::{
    numeric::Decimal,
    program::{
        limits::{Budget, ProgramLimits, Resource},
        pcml::{CompiledNode, CompiledSchema, InputValue, InputValues, PcmlSchema, ScalarCodec},
        values::Value,
        xml::Document,
    },
    secret::SecretBytes,
};
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
fn compile(fields: &str) -> CompiledSchema {
    let xml = format!("<pcml version='4.0'><program name='p'>{fields}</program></pcml>");
    let mut b = budget();
    let doc = Document::parse(SecretBytes::new(xml.into_bytes()), &mut b).unwrap();
    CompiledSchema::compile(PcmlSchema::parse(doc, &mut b).unwrap(), &mut b).unwrap()
}
fn field(graph: &CompiledSchema, index: usize) -> CompiledNode<'_> {
    graph
        .programs()
        .next()
        .unwrap()
        .node()
        .children()
        .nth(index)
        .unwrap()
}

/// Initial byte patterns retain Source's single-byte tokens and repeat-last, without silent suffix loss.
#[test]
fn source_byte_initializers_preserve_exact_tokens_and_reject_source_discarded_bytes() {
    for (text, expected) in [
        ("1 2", [1, 2, 2, 2]),
        ("1,2", [1, 2, 2, 2]),
        ("", [0; 4]),
        ("80", [80; 4]),
        ("FF", [255; 4]),
        ("0xFF", [255; 4]),
        ("037", [31; 4]),
        ("#7F", [127; 4]),
        ("-0x80", [128; 4]),
        ("F", [15; 4]),
        ("٠٣٧", [37; 4]),
        ("١٢٧", [127; 4]),
        ("0x７Ｆ", [127; 4]),
        ("x&apos;FF&apos;", [255; 4]),
    ] {
        let graph = compile(&format!(
            "<data type='byte' length='4' usage='input' init='{text}'/>"
        ));
        let codec = ScalarCodec::new(field(&graph, 0), 4, 37).unwrap();
        let mut b = budget();
        let value = InputValue::from_init(&codec, &mut b).unwrap().unwrap();
        let Value::Raw(bytes) = value.root().value().unwrap() else {
            panic!("expected raw byte initializer")
        };
        assert_eq!(bytes.expose(), expected);
    }
    for text in [
        "128",
        "255",
        "12AB",
        "00ff",
        "ABC",
        "x&apos;ABC&apos;",
        "1 2 3 4 5",
        "1&#9;2",
        "#FF",
        "+0xFF",
        "-129",
        "ＦＦ",
        "0xＦＦ",
    ] {
        let graph = compile(&format!(
            "<data type='byte' length='4' usage='input' init='{text}'/>"
        ));
        let codec = ScalarCodec::new(field(&graph, 0), 4, 37).unwrap();
        assert!(InputValue::from_init(&codec, &mut budget()).is_err());
    }
}

/// Decimal syntax is lossless, with exact rescaling and the retained negative-zero sign.
#[test]
fn source_decimal_initializer_forms_are_exact_and_rounding_is_never_implicit() {
    for (text, expected) in [
        (".5", vec![5, 0]),
        ("5.", vec![5, 0, 0]),
        ("+١.٥", vec![1, 5, 0]),
        ("1E+2", vec![1, 0, 0, 0, 0]),
        ("1e-2", vec![0, 1]),
        ("1.230", vec![1, 2, 3]),
        ("1e١", vec![1, 0, 0, 0]),
    ] {
        let graph = compile(&format!(
            "<data type='packed' length='8' precision='2' usage='input' init='{text}'/>"
        ));
        let codec = ScalarCodec::new(field(&graph, 0), 8, 37).unwrap();
        let value = InputValue::from_init(&codec, &mut budget())
            .unwrap()
            .unwrap();
        let Value::Decimal(value) = value.root().value().unwrap() else {
            panic!("expected decimal")
        };
        assert_eq!(value.expose_digits(), expected);
        assert_eq!(value.scale(), 2);
        assert!(!value.is_negative());
    }
    let graph =
        compile("<data type='packed' length='5' precision='2' usage='input' init='-0.00'/>");
    let codec = ScalarCodec::new(field(&graph, 0), 5, 37).unwrap();
    let value = InputValue::from_init(&codec, &mut budget())
        .unwrap()
        .unwrap();
    let Value::Decimal(value) = value.root().value().unwrap() else {
        panic!("expected signed decimal zero")
    };
    assert!(value.is_negative());
    assert!(value.expose_digits().iter().all(|d| *d == 0));
    for text in ["1.235", "1.245", "1_0", "1.2 "] {
        let graph = compile(&format!(
            "<data type='packed' length='8' precision='2' usage='input' init='{text}'/>"
        ));
        let codec = ScalarCodec::new(field(&graph, 0), 8, 37).unwrap();
        assert!(InputValue::from_init(&codec, &mut budget()).is_err());
    }
}

/// Decimal scale is bounded after applying the exponent; the exponent alone need not fit signed int32.
#[test]
fn source_decimal_exponent_limits_apply_to_the_resulting_scale() {
    for (text, accepted) in [
        ("0e-2147483648", false),
        ("0e2147483647", true),
        ("0e2147483648", true),
        ("0e-2147483647", true),
        ("0e2147483649", false),
        ("0.0e2147483649", true),
    ] {
        let graph = compile(&format!(
            "<data type='packed' length='8' precision='2' usage='input' init='{text}'/>"
        ));
        let codec = ScalarCodec::new(field(&graph, 0), 8, 37).unwrap();
        assert_eq!(
            InputValue::from_init(&codec, &mut budget()).is_ok(),
            accepted
        );
    }
}

/// A struct initializer has no scalar interpretation, including an explicitly empty initializer.
#[test]
fn source_struct_initializers_cannot_be_silently_ignored_by_value_grouping() {
    for (attribute, accepted) in [("", true), ("init=''", false), ("init='x'", false)] {
        let xml = format!(
            "<pcml version='4.0'><program name='p'><struct name='S'><data type='int' length='4'/></struct><data name='v' type='struct' struct='p.S' {attribute}/></program></pcml>"
        );
        let mut b = budget();
        let doc = Document::parse(SecretBytes::new(xml.into_bytes()), &mut b).unwrap();
        let schema = PcmlSchema::parse(doc, &mut b).unwrap();
        assert_eq!(CompiledSchema::compile(schema, &mut b).is_ok(), accepted);
    }
}

/// Width is measured in wire bytes for char; padding follows each strict CCSID's complete space unit.
#[test]
fn source_character_byte_width_padding_and_native_complete_units_are_preserved() {
    for (ccsid, width, text, expected) in [
        (37, 4, "A", vec![193, 64, 64, 64]),
        (1200, 4, "A", vec![0, 65, 0, 32]),
        (1208, 4, "あ", vec![227, 129, 130, 32]),
        (930, 8, "あ", vec![14, 68, 129, 15, 64, 64, 64, 64]),
    ] {
        let graph = compile(&format!(
            "<data type='char' length='{width}' ccsid='{ccsid}' usage='input'/>"
        ));
        let codec = ScalarCodec::new(field(&graph, 0), width, ccsid).unwrap();
        assert_eq!(
            codec
                .encode(&Value::text(text.into()), &mut budget())
                .unwrap()
                .expose(),
            expected
        );
    }
    let graph = compile("<data type='char' length='3' ccsid='1200' usage='input'/>");
    let codec = ScalarCodec::new(field(&graph, 0), 3, 1200).unwrap();
    assert!(
        codec
            .encode(&Value::text("A".into()), &mut budget())
            .is_err()
    );
}

/// Source's explicit left loop counts UTF16 units and stops early on long whitespace prefixes.
#[test]
fn explicit_trim_uses_source_utf16_boundary_while_absence_preserves_the_input() {
    for (text, mode, expected) in [
        ("  A  ", None, "  A  "),
        ("  A  ", Some("none"), "  A  "),
        ("  A  ", Some("right"), "  A"),
        ("  A  ", Some("left"), "A  "),
        ("  A  ", Some("both"), "A"),
        ("    ", Some("left"), "  "),
        ("    ", Some("both"), ""),
        ("    A ", Some("left"), " A "),
        ("    A ", Some("both"), " A"),
        ("   😀", Some("left"), "😀"),
        ("\tA\t", Some("both"), "\tA\t"),
        ("\u{a0}A\u{a0}", Some("both"), "\u{a0}A\u{a0}"),
        (" \0A\0 ", Some("both"), "A"),
    ] {
        let trim = mode.map(|m| format!("trim='{m}'")).unwrap_or_default();
        let graph = compile(&format!(
            "<data type='char' length='{}' ccsid='1208' usage='output' {trim}/>",
            text.len()
        ));
        let codec = ScalarCodec::new(field(&graph, 0), text.len(), 1208).unwrap();
        let value = codec.decode(text.as_bytes(), &mut budget()).unwrap();
        let Value::Text(decoded) = &value else {
            panic!("expected text")
        };
        assert_eq!(decoded.as_str(), expected);
    }
}

/// Source's broad unsigned constructor admission never authorizes truncation in the native typed values.
#[test]
fn native_unsigned_init_limits_and_explicit_float_payload_bits_are_not_coerced() {
    for text in ["65536", "-1"] {
        let graph = compile(&format!(
            "<data type='int' length='2' precision='16' usage='input' init='{text}'/>"
        ));
        assert!(
            InputValue::from_init(
                &ScalarCodec::new(field(&graph, 0), 2, 37).unwrap(),
                &mut budget()
            )
            .is_err()
        );
    }
    let graph = compile(
        "<data type='int' length='8' precision='64' usage='input' init='18446744073709551615'/><data type='float' length='4' usage='input' init='0x1.8p1'/>",
    );
    let value = InputValue::from_init(
        &ScalarCodec::new(field(&graph, 0), 8, 37).unwrap(),
        &mut budget(),
    )
    .unwrap()
    .unwrap();
    assert!(matches!(value.root().value(), Some(Value::U64(u64::MAX))));
    let codec = ScalarCodec::new(field(&graph, 1), 4, 37).unwrap();
    let value = InputValue::from_init(&codec, &mut budget())
        .unwrap()
        .unwrap();
    assert!(matches!(
        value.root().value(),
        Some(Value::F32Bits(0x4040_0000))
    ));
    assert_eq!(
        codec
            .encode(&Value::F32Bits(0x7fc1_2345), &mut budget())
            .unwrap()
            .expose(),
        [0x7f, 0xc1, 0x23, 0x45]
    );
}

/// Capacity of transferred text, raw bytes and decimals is charged before the new scalar arena.
#[test]
fn variable_value_spare_capacity_cannot_hide_behind_a_short_logical_input() {
    let graph = compile(
        "<data type='char' length='1' usage='input'/><data type='byte' length='1' usage='input'/><data type='packed' length='1' usage='input'/>",
    );
    for index in 0..3 {
        let (value, capacity) = match index {
            0 => {
                let mut text = String::with_capacity(4096);
                text.push('A');
                let capacity = text.capacity();
                (Value::text(text), capacity)
            }
            1 => {
                let mut bytes = Vec::with_capacity(4096);
                bytes.push(1);
                let capacity = bytes.capacity();
                (Value::Raw(SecretBytes::new(bytes)), capacity)
            }
            _ => {
                let mut digits = Vec::with_capacity(4096);
                digits.push(1);
                let capacity = digits.capacity();
                (
                    Value::Decimal(Decimal::new(false, digits, 0).unwrap()),
                    capacity,
                )
            }
        };
        let mut low = Budget::new(
            ProgramLimits::default()
                .with_limit(Resource::TotalBytes, capacity - 1)
                .unwrap(),
        );
        assert!(InputValue::scalar(field(&graph, index), value, &mut low).is_err());
    }
    let graph = compile("<data name='n' type='int' length='4' usage='input'/>");
    let empty = InputValues::new(graph.programs().next().unwrap(), vec![], &mut budget()).unwrap();
    assert!(empty.get(&field(&graph, 0)).unwrap().is_none());
    let mut no_bytes = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, 0)
            .unwrap(),
    );
    assert!(InputValue::scalar(field(&graph, 0), Value::I32(1), &mut no_bytes).is_err());
    // This cap admits an empty container's metadata but not the caller's large spare vector.
    let roots = Vec::with_capacity(1024);
    let mut small = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, 4095)
            .unwrap(),
    );
    assert!(InputValues::new(graph.programs().next().unwrap(), roots, &mut small).is_err());
}
