use ts5250_hostserver::{
    numeric::Decimal,
    program::{
        error::ErrorKind,
        limits::{Budget, ProgramLimits, Resource},
        pcml::{
            CompiledNode, CompiledSchema, InputKind, InputValue, InputValues, PcmlSchema,
            ScalarCodec,
        },
        values::Value,
        xml::Document,
    },
    secret::SecretBytes,
};
/// Synthetic declarations only; these tests need no Java, host, source file or external runtime.
fn compile_schema(children: &str) -> CompiledSchema {
    let text = format!("<pcml version='4.0'><program name='P'>{children}</program></pcml>");
    let mut budget = new_budget();
    let doc = Document::parse(SecretBytes::new(text.into_bytes()), &mut budget).unwrap();
    let parsed = PcmlSchema::parse(doc, &mut budget).unwrap();
    CompiledSchema::compile(parsed, &mut budget).unwrap()
}
/// Start a distinct value-ownership budget; XML/compile have their own long-lived immutable owner.
fn new_budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
/// Borrow a direct synthetic parameter by name without exposing names in assertion diagnostics.
fn node<'a>(schema: &'a CompiledSchema, name: &str) -> CompiledNode<'a> {
    schema
        .programs()
        .next()
        .unwrap()
        .node()
        .children()
        .find(|n| n.source().expose_name() == Some(name))
        .expect("synthetic node")
}
/// Borrow a direct field of a synthetic struct instance.
fn field<'a>(node: &CompiledNode<'a>, name: &str) -> CompiledNode<'a> {
    node.children()
        .find(|n| n.source().expose_name() == Some(name))
        .expect("synthetic field")
}
/// Materialize only one explicit init; absence and fixed errors stay visible to the caller.
fn init<'a>(
    schema: &'a CompiledSchema,
    name: &str,
    length: usize,
    ccsid: u32,
    budget: &mut Budget,
) -> Result<Option<InputValue<'a>>, ts5250_hostserver::program::error::ProgramError> {
    let codec = ScalarCodec::new(node(schema, name), length, ccsid)?;
    InputValue::from_init(&codec, budget)
}

#[test]
fn inputs_preserve_affinity_order_absence_and_explicit_scalar_types() {
    let schema = compile_schema(
        "<data name='A' type='int' length='4' usage='input'/><data name='B' type='char' length='4' init='kept' usage='input'/>",
    );
    let mut budget = new_budget();
    let value = InputValue::scalar(node(&schema, "A"), Value::I32(7), &mut budget).unwrap();
    let inputs =
        InputValues::new(schema.programs().next().unwrap(), vec![value], &mut budget).unwrap();
    assert!(
        inputs
            .program()
            .same_program(&schema.programs().next().unwrap())
    );
    assert_eq!(inputs.roots().count(), 1);
    assert!(inputs.get(&node(&schema, "B")).unwrap().is_none());
    assert!(matches!(
        inputs.get(&node(&schema, "A")).unwrap().unwrap().value(),
        Some(Value::I32(7))
    ));
    let other = compile_schema("<data name='A' type='int' length='4'/>");
    assert!(inputs.get(&node(&other, "A")).is_err());
    assert!(InputValue::scalar(node(&schema, "A"), Value::U32(7), &mut budget).is_err());
}

#[test]
fn struct_fields_and_arrays_are_flat_and_static_shape_is_checked_without_defaults() {
    let schema = compile_schema(
        "<struct name='S' count='2'><data name='X' type='int' length='2'/><data name='Y' type='byte' length='1' usage='output'/></struct><data name='N' type='int' length='4'/><data name='D' type='byte' length='1' count='N'/>",
    );
    let mut budget = new_budget();
    let make = |budget: &mut Budget| {
        let s = node(&schema, "S");
        let x = InputValue::scalar(field(&s, "X"), Value::I16(1), budget).unwrap();
        let y = InputValue::scalar(
            field(&s, "Y"),
            Value::Raw(SecretBytes::new(vec![2])),
            budget,
        )
        .unwrap();
        InputValue::structure(s, vec![y, x], budget).unwrap()
    };
    let values = InputValue::array(
        node(&schema, "S"),
        vec![make(&mut budget), make(&mut budget)],
        &mut budget,
    )
    .unwrap();
    assert_eq!(values.root().kind(), InputKind::Array);
    assert_eq!(values.root().children().count(), 2);
    let element = values.root().children().next().unwrap();
    assert_eq!(element.kind(), InputKind::Struct);
    assert_eq!(element.children().count(), 2);
    assert_eq!(element.parent().unwrap().index(), values.root().index());
    let dynamic = InputValue::array(node(&schema, "D"), vec![], &mut budget).unwrap();
    let inputs = InputValues::new(
        schema.programs().next().unwrap(),
        vec![dynamic, values],
        &mut budget,
    )
    .unwrap();
    assert_eq!(inputs.roots().count(), 2);
    assert!(InputValue::array(node(&schema, "S"), vec![make(&mut budget)], &mut budget).is_err());
    assert!(
        InputValues::new(
            schema.programs().next().unwrap(),
            vec![make(&mut budget)],
            &mut budget
        )
        .is_err()
    );
}

#[test]
fn duplicate_extra_foreign_and_typedef_instance_fields_are_rejected() {
    let graph = compile_schema(
        "<struct name='S'><data name='X' type='int' length='4'/></struct><data name='A' type='int' length='4'/>",
    );
    let mut budget = new_budget();
    let a = || node(&graph, "A");
    let first = InputValue::scalar(a(), Value::I32(1), &mut budget).unwrap();
    let second = InputValue::scalar(a(), Value::I32(2), &mut budget).unwrap();
    assert!(
        InputValues::new(
            graph.programs().next().unwrap(),
            vec![first, second],
            &mut budget
        )
        .is_err()
    );
    let leaf =
        InputValue::scalar(field(&node(&graph, "S"), "X"), Value::I32(1), &mut budget).unwrap();
    assert!(InputValues::new(graph.programs().next().unwrap(), vec![leaf], &mut budget).is_err());
    let foreign = compile_schema("<data name='A' type='int' length='4'/>");
    let value = InputValue::scalar(node(&foreign, "A"), Value::I32(1), &mut budget).unwrap();
    assert!(InputValues::new(graph.programs().next().unwrap(), vec![value], &mut budget).is_err());
    let mut parsing = new_budget();
    let doc=Document::parse(SecretBytes::new(b"<pcml version='4.0'><struct name='T'><data name='X' type='int' length='4'/></struct><program name='P'><data name='S' type='struct' struct='T'/></program></pcml>".to_vec()),&mut parsing).unwrap();
    let parsed = PcmlSchema::parse(doc, &mut parsing).unwrap();
    let graph = CompiledSchema::compile(parsed, &mut parsing).unwrap();
    let original = graph
        .node(0)
        .unwrap()
        .children()
        .find(|n| n.source().expose_name() == Some("T"))
        .unwrap();
    let field_value =
        InputValue::scalar(field(&original, "X"), Value::I32(1), &mut budget).unwrap();
    assert!(InputValue::structure(node(&graph, "S"), vec![field_value], &mut budget).is_err());
}

#[test]
fn caller_retained_text_raw_decimal_and_container_capacity_are_admitted_before_storage() {
    let graph = compile_schema(
        "<data name='T' type='char' length='1'/><data name='B' type='byte' length='1'/><data name='D' type='packed' length='2'/>",
    );
    let mut text = String::with_capacity(4096);
    text.push('A');
    let mut limited = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, 4095)
            .unwrap(),
    );
    assert_eq!(
        InputValue::scalar(node(&graph, "T"), Value::text(text), &mut limited)
            .unwrap_err()
            .kind(),
        ErrorKind::Limit
    );
    let mut raw = Vec::with_capacity(4096);
    raw.push(1);
    let mut limited = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, 4095)
            .unwrap(),
    );
    assert_eq!(
        InputValue::scalar(
            node(&graph, "B"),
            Value::Raw(SecretBytes::new(raw)),
            &mut limited
        )
        .unwrap_err()
        .kind(),
        ErrorKind::Limit
    );
    let mut digits = Vec::with_capacity(4096);
    digits.push(1);
    let decimal = Decimal::new(false, digits, 0).unwrap();
    let mut limited = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, 4095)
            .unwrap(),
    );
    assert_eq!(
        InputValue::scalar(node(&graph, "D"), Value::Decimal(decimal), &mut limited)
            .unwrap_err()
            .kind(),
        ErrorKind::Limit
    );
    let roots = Vec::with_capacity(1024);
    let mut limited = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, 1)
            .unwrap(),
    );
    assert_eq!(
        InputValues::new(graph.programs().next().unwrap(), roots, &mut limited)
            .unwrap_err()
            .kind(),
        ErrorKind::Limit
    );
}

#[test]
fn value_metadata_capacity_exact_boundary_and_lower_shape_limits_are_enforced() {
    let graph = compile_schema("<struct name='S'><data name='X' type='int' length='4'/></struct>");
    let build = |budget: &mut Budget| {
        let s = node(&graph, "S");
        let x = InputValue::scalar(field(&s, "X"), Value::I32(1), budget)?;
        let group = InputValue::structure(s, vec![x], budget)?;
        InputValues::new(graph.programs().next().unwrap(), vec![group], budget)
    };
    let mut baseline = new_budget();
    assert!(build(&mut baseline).is_ok());
    let cost = baseline.used(Resource::TotalBytes);
    for (cap, ok) in [(cost, true), (cost - 1, false)] {
        let mut limited = Budget::new(
            ProgramLimits::default()
                .with_limit(Resource::TotalBytes, cap)
                .unwrap(),
        );
        assert_eq!(build(&mut limited).is_ok(), ok);
    }
    for resource in [Resource::XmlDepth, Resource::ArrayElements] {
        let mut limited = Budget::new(ProgramLimits::default().with_limit(resource, 0).unwrap());
        assert_eq!(
            InputValue::scalar(field(&node(&graph, "S"), "X"), Value::I32(1), &mut limited)
                .unwrap_err()
                .kind(),
            ErrorKind::Limit
        );
    }
    for (resource, cap) in [(Resource::XmlDepth, 1), (Resource::ArrayElements, 1)] {
        let mut limited = Budget::new(ProgramLimits::default().with_limit(resource, cap).unwrap());
        assert_eq!(build(&mut limited).unwrap_err().kind(), ErrorKind::Limit);
    }
}

#[test]
fn integer_init_is_bmp_exact_and_unsigned_overflow_never_truncates() {
    for (kind, length, precision, source, ok) in [
        ("S", 2, 15, "+١٢٧", true),
        ("S", 2, 15, "32768", false),
        ("S", 2, 15, " 1", false),
        ("S", 2, 15, "0x10", false),
        ("U", 2, 16, "65535", true),
        ("U", 2, 16, "65536", false),
        ("U", 2, 16, "-1", false),
        ("L", 8, 64, "18446744073709551615", true),
        ("L", 8, 64, "18446744073709551616", false),
    ] {
        let graph = compile_schema(&format!(
            "<data name='{kind}' type='int' length='{length}' precision='{precision}' init='{source}'/>"
        ));
        let mut budget = new_budget();
        let result = init(&graph, kind, length, 37, &mut budget);
        assert_eq!(result.is_ok(), ok);
        if kind == "L" && ok {
            assert!(matches!(
                result.unwrap().unwrap().root().value(),
                Some(Value::U64(u64::MAX))
            ));
        }
    }
}

#[test]
fn decimal_init_rescales_exactly_and_keeps_negative_zero_without_rounding() {
    for (source, digits) in [
        (".5", vec![5, 0]),
        ("5.", vec![5, 0, 0]),
        ("+١.٥", vec![1, 5, 0]),
        ("1E+2", vec![1, 0, 0, 0, 0]),
        ("1e-2", vec![0, 1]),
        ("1.230", vec![1, 2, 3]),
        ("1e١", vec![1, 0, 0, 0]),
    ] {
        let graph = compile_schema(&format!(
            "<data name='D' type='packed' length='5' precision='2' init='{source}'/>"
        ));
        let mut budget = new_budget();
        let value = init(&graph, "D", 5, 37, &mut budget).unwrap().unwrap();
        let Some(Value::Decimal(decimal)) = value.root().value() else {
            panic!("decimal type")
        };
        assert!(decimal.expose_digits() == digits);
        assert_eq!(decimal.scale(), 2);
    }
    for source in ["1.234", "1e10", "", ".", "1_2", "1 "] {
        let graph = compile_schema(&format!(
            "<data name='D' type='zoned' length='5' precision='2' init='{source}'/>"
        ));
        assert!(init(&graph, "D", 5, 37, &mut new_budget()).is_err());
    }
    let graph =
        compile_schema("<data name='D' type='packed' length='31' precision='31' init='-0e1000'/>");
    let value = init(&graph, "D", 31, 37, &mut new_budget())
        .unwrap()
        .unwrap();
    let Some(Value::Decimal(d)) = value.root().value() else {
        panic!("decimal type")
    };
    assert!(d.is_negative());
    assert_eq!(d.scale(), 31);
    assert!(d.expose_digits().iter().all(|d| *d == 0));
    let graph = compile_schema("<data name='D' type='packed' length='5' precision='2'/>");
    assert!(
        InputValue::scalar(
            node(&graph, "D"),
            Value::Decimal(Decimal::parse("1.230".to_owned()).unwrap()),
            &mut new_budget()
        )
        .is_err()
    );
}

#[test]
fn byte_init_tokens_repeat_last_and_reject_source_information_loss() {
    for (source, expected) in [
        ("", vec![0, 0, 0, 0]),
        ("1 2", vec![1, 2, 2, 2]),
        ("80", vec![80, 80, 80, 80]),
        ("-1 FF 0xFF", vec![255, 255, 255, 255]),
        ("037 #7F", vec![31, 127, 127, 127]),
        ("0x７Ｆ ٠٣٧ -0x80 F", vec![127, 37, 128, 15]),
        ("x&apos;F&apos; X&apos;7f&apos;", vec![15, 127, 127, 127]),
    ] {
        let graph = compile_schema(&format!(
            "<data name='B' type='byte' length='4' init='{source}'/>"
        ));
        let value = init(&graph, "B", 4, 37, &mut new_budget())
            .unwrap()
            .unwrap();
        assert!(matches!(value.root().value(),Some(Value::Raw(raw)) if raw.expose()==expected));
    }
    for source in [
        "128",
        "255",
        "12AB",
        "00ff",
        "ABC",
        "x&apos;ABC&apos;",
        "1 2 3 4 5",
        "#FF",
        "+0xFF",
        "-129",
        "ＦＦ",
        "0xＦＦ",
        "GG",
        "1&#9;2",
    ] {
        let graph = compile_schema(&format!(
            "<data name='B' type='byte' length='4' init='{source}'/>"
        ));
        assert!(init(&graph, "B", 4, 37, &mut new_budget()).is_err());
    }
    let graph = compile_schema("<data name='B' type='byte' length='4' init='1\t2'/>");
    let value = init(&graph, "B", 4, 37, &mut new_budget())
        .unwrap()
        .unwrap();
    assert!(matches!(value.root().value(),Some(Value::Raw(raw)) if raw.expose()==[1,2,2,2]));
}

#[test]
fn float_init_uses_the_shared_lexical_kernel_and_caller_bits_stay_lossless() {
    let graph = compile_schema(
        "<data name='F' type='float' length='4' init=' 0x1.8p1f '/><data name='D' type='float' length='8' init='-0.0'/>",
    );
    let f = init(&graph, "F", 4, 37, &mut new_budget())
        .unwrap()
        .unwrap();
    assert!(matches!(
        f.root().value(),
        Some(Value::F32Bits(0x4040_0000))
    ));
    let d = init(&graph, "D", 8, 37, &mut new_budget())
        .unwrap()
        .unwrap();
    assert!(matches!(
        d.root().value(),
        Some(Value::F64Bits(0x8000_0000_0000_0000))
    ));
    let codec = ScalarCodec::new(node(&graph, "D"), 8, 37).unwrap();
    let bits = 0x7ff8_0000_0000_1234;
    let encoded = codec
        .encode(&Value::F64Bits(bits), &mut new_budget())
        .unwrap();
    assert!(encoded.expose() == bits.to_be_bytes());
    assert!(
        matches!(codec.decode(encoded.expose(),&mut new_budget()).unwrap(),Value::F64Bits(n) if n==bits)
    );
}

#[test]
fn char_padding_is_byte_based_strict_and_explicit_init_is_not_trimmed() {
    let graph = compile_schema(
        "<data name='T' type='char' length='4' ccsid='1208' trim='both' init=' A '/><data name='M' type='char' length='8' ccsid='939'/><data name='U' type='char' length='3' ccsid='1200'/>",
    );
    let value = init(&graph, "T", 4, 1208, &mut new_budget())
        .unwrap()
        .unwrap();
    assert!(matches!(value.root().value(),Some(Value::Text(text)) if text.as_str()==" A "));
    let codec = ScalarCodec::new(node(&graph, "T"), 4, 1208).unwrap();
    let encoded = codec
        .encode(value.root().value().unwrap(), &mut new_budget())
        .unwrap();
    assert!(encoded.expose() == b" A  ");
    assert!(
        matches!(codec.decode(encoded.expose(),&mut new_budget()).unwrap(),Value::Text(ref text) if text.as_str()=="A")
    );
    let mixed = ScalarCodec::new(node(&graph, "M"), 8, 939).unwrap();
    let bytes = mixed
        .encode(&Value::text("一".to_owned()), &mut new_budget())
        .unwrap();
    assert_eq!(bytes.len(), 8);
    assert!(
        matches!(mixed.decode(bytes.expose(),&mut new_budget()).unwrap(),Value::Text(ref text) if text.starts_with('一'))
    );
    let odd = ScalarCodec::new(node(&graph, "U"), 3, 1200).unwrap();
    assert!(
        odd.encode(&Value::text("A".to_owned()), &mut new_budget())
            .is_err()
    );
    assert!(odd.decode(&[0, 65, 0], &mut new_budget()).is_err());
    assert!(ScalarCodec::new(node(&graph, "T"), 3, 1208).is_err());
    assert!(ScalarCodec::new(node(&graph, "T"), 4, 37).is_err());
}

#[test]
fn trim_preserves_utf16_left_loop_quirk_and_only_nul_space_are_removed() {
    for (source, left, both) in [
        ("    ", "  ", ""),
        ("    A", " A", " A"),
        ("    A ", " A ", " A"),
        ("   😀", "😀", "😀"),
        ("  A  ", "A  ", "A"),
    ] {
        for (mode, expected) in [("left", left), ("both", both)] {
            let graph = compile_schema(&format!(
                "<data name='T' type='char' length='{}' ccsid='1208' trim='{mode}'/>",
                source.len()
            ));
            let codec = ScalarCodec::new(node(&graph, "T"), source.len(), 1208).unwrap();
            let value = codec.decode(source.as_bytes(), &mut new_budget()).unwrap();
            assert!(matches!(value,Value::Text(ref text) if text.as_str()==expected));
        }
    }
    for trim in ["", " trim='none'", " trim='right'", " trim='both'"] {
        let input = "\t\u{00a0}A\0 ";
        let graph = compile_schema(&format!(
            "<data name='T' type='char' length='{}' ccsid='1208'{trim}/>",
            input.len()
        ));
        let codec = ScalarCodec::new(node(&graph, "T"), input.len(), 1208).unwrap();
        let result = codec.decode(input.as_bytes(), &mut new_budget()).unwrap();
        let expected = if trim.contains("right") || trim.contains("both") {
            "\t\u{00a0}A"
        } else {
            input
        };
        assert!(matches!(result,Value::Text(ref text) if text.as_str()==expected));
    }
}

#[test]
fn init_absence_empty_text_and_input_formatting_never_disclose_canaries() {
    let graph = compile_schema(
        "<data name='canaryName' type='char' length='4' init=''/><data name='Missing' type='char' length='4'/>",
    );
    assert!(
        init(&graph, "Missing", 4, 37, &mut new_budget())
            .unwrap()
            .is_none()
    );
    let value = init(&graph, "canaryName", 4, 37, &mut new_budget())
        .unwrap()
        .unwrap();
    assert!(matches!(value.root().value(),Some(Value::Text(text)) if text.is_empty()));
    let mut b = new_budget();
    let value = InputValue::scalar(
        node(&graph, "canaryName"),
        Value::text("canaryValue".to_owned()),
        &mut b,
    )
    .unwrap();
    let root = value.root();
    let children = root.children();
    let codec = ScalarCodec::new(node(&graph, "canaryName"), 4, 37).unwrap();
    let formatted =
        format!("{value:?} {value} {root:?} {root} {children:?} {children} {codec:?} {codec}");
    assert!(!formatted.contains("canaryName"));
    assert!(!formatted.contains("canaryValue"));
}
