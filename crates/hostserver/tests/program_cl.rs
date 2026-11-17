use ts5250_hostserver::{
    program::{
        cl::{self, ClArgument, ClValue},
        definition::CommandDefinition,
        error::ErrorKind,
        limits::{Budget, ProgramLimits, Resource},
        values::Decimal,
        xml::Document,
    },
    secret::SecretBytes,
};
/// Independently authored definitions exercise grammar facts without vendor XML or prompt text.
fn definition(body: &str) -> CommandDefinition {
    let raw = format!("<QcdCLCmd><Cmd CmdName='SAMPLE' CmdLib='TESTLIB'>{body}</Cmd></QcdCLCmd>");
    let mut budget = budget();
    let xml = Document::parse(SecretBytes::new(raw.into_bytes()), &mut budget).unwrap();
    CommandDefinition::parse(xml, &mut budget).unwrap()
}
/// Each test owns a fresh cumulative retained-asset budget.
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
/// A synthetic fully specified scalar parameter avoids relying on host defaults.
fn scalar(keyword: &str, kind: &str, len: &str, min: u32, max: u32, extra: &str) -> String {
    format!(
        "<Parm Kwd='{keyword}' Type='{kind}' Min='{min}' Max='{max}' Rstd='NO' {len}>{extra}</Parm>"
    )
}
/// Native arguments transfer an already erasing value and an exact keyword.
fn arg(keyword: &str, value: ClValue, budget: &mut Budget) -> ClArgument {
    ClArgument::new(keyword.to_owned(), value, budget).unwrap()
}

#[test]
fn quote_escaping_order_and_explicit_strict_encoding_use_one_result_owner() {
    let def = definition(
        &(scalar("FIRST", "CHAR", "Len='40'", 0, 1, "")
            + &scalar("SECOND", "NAME", "Len='10'", 1, 1, "")),
    );
    let mut b = budget();
    let text = ClValue::text("a'b ) CMD(&X)".to_owned(), &mut b).unwrap();
    let name = ClValue::name("@ABC_1".to_owned(), &mut b).unwrap();
    let args = [arg("SECOND", name, &mut b), arg("FIRST", text, &mut b)];
    let result = cl::build(&def, &args, 37, &mut b).unwrap();
    assert!(result.expose_text() == "TESTLIB/SAMPLE FIRST('a''b ) CMD(&X)') SECOND(@ABC_1)");
    assert_eq!(result.ccsid(), 37);
    assert_eq!(result.encoded_len(), result.expose_text().len());
    let ptr = result.expose_text().as_ptr();
    let text = result.into_text();
    assert_eq!(text.as_ptr(), ptr);
}

#[test]
fn list_and_element_positions_do_not_add_or_lose_parentheses() {
    let def = definition(
        &(scalar("WORDS", "CHAR", "Len='4'", 0, 3, "")
            + &scalar(
                "TUPLE",
                "ELEM",
                "",
                0,
                1,
                "<Elem Type='CHAR' Len='4' Min='1' Max='2' Rstd='NO'/><Elem Type='INT2' Min='1' Max='1' Rstd='NO'/>",
            )),
    );
    let mut b = budget();
    let a = ClValue::text("a".to_owned(), &mut b).unwrap();
    let c = ClValue::text("c".to_owned(), &mut b).unwrap();
    let words = ClValue::list(vec![a, c], &mut b).unwrap();
    let a = ClValue::text("x".to_owned(), &mut b).unwrap();
    let c = ClValue::text("y".to_owned(), &mut b).unwrap();
    let repeated = ClValue::list(vec![a, c], &mut b).unwrap();
    let number = ClValue::integer(7, &mut b).unwrap();
    let tuple = ClValue::elements(vec![repeated, number], &mut b).unwrap();
    let args = [arg("TUPLE", tuple, &mut b), arg("WORDS", words, &mut b)];
    assert!(
        cl::build(&def, &args, 37, &mut b).unwrap().expose_text()
            == "TESTLIB/SAMPLE WORDS('a' 'c') TUPLE(('x' 'y') 7)"
    );
    let def = definition(&scalar(
        "PAIRS",
        "ELEM",
        "",
        0,
        2,
        "<Elem Type='INT2' Min='1' Max='1' Rstd='NO'/><Elem Type='INT2' Min='1' Max='1' Rstd='NO'/>",
    ));
    let mut tuples = Vec::new();
    for pair in [[1, 2], [3, 4]] {
        let a = ClValue::integer(pair[0], &mut b).unwrap();
        let c = ClValue::integer(pair[1], &mut b).unwrap();
        tuples.push(ClValue::elements(vec![a, c], &mut b).unwrap());
    }
    let value = ClValue::list(tuples, &mut b).unwrap();
    let args = [arg("PAIRS", value, &mut b)];
    assert!(
        cl::build(&def, &args, 37, &mut b).unwrap().expose_text()
            == "TESTLIB/SAMPLE PAIRS((1 2) (3 4))"
    );
}

#[test]
fn special_membership_keeps_host_mapping_and_bypasses_ordinary_character_width() {
    let def = definition(&scalar(
        "MODE",
        "CHAR",
        "Len='1'",
        0,
        1,
        "<SpcVal><Value Val='*PRINT' MapTo='P'/><Value Val='*'/></SpcVal>",
    ));
    let mut b = budget();
    let value = ClValue::special("*PRINT".to_owned(), &mut b).unwrap();
    let args = [arg("MODE", value, &mut b)];
    assert!(
        cl::build(&def, &args, 37, &mut b).unwrap().expose_text() == "TESTLIB/SAMPLE MODE(*PRINT)"
    );
    let value = ClValue::special("*OTHER".to_owned(), &mut b).unwrap();
    let args = [arg("MODE", value, &mut b)];
    assert_eq!(
        cl::build(&def, &args, 37, &mut b).unwrap_err().kind(),
        ErrorKind::InvalidValue
    );
    for token in ["", "*X Y", "*X'", "(X)", "A/B", "&X", "A;B", "A=B"] {
        assert!(ClValue::special(token.to_owned(), &mut b).is_err());
    }
    assert!(ClValue::special("*".to_owned(), &mut b).is_ok());
    let quote = ClValue::text("'".to_owned(), &mut b).unwrap();
    let args = [arg("MODE", quote, &mut b)];
    assert!(
        cl::build(&def, &args, 37, &mut b).unwrap().expose_text() == "TESTLIB/SAMPLE MODE('''')"
    );
    for name in ["lower", "A/B", "A B", "1ABC"] {
        assert_eq!(
            ClValue::name(name.to_owned(), &mut b).unwrap_err().kind(),
            ErrorKind::InvalidName
        );
    }
    let raw = "<Parm Kwd='MODE' Type='CHAR' Len='8' Min='0' Max='1' Rstd='YES'><Values><Value Val='a&amp;b'/></Values></Parm>";
    let def = definition(raw);
    let value = ClValue::text("a&b".to_owned(), &mut b).unwrap();
    let args = [arg("MODE", value, &mut b)];
    assert!(cl::build(&def, &args, 37, &mut b).is_ok());
    let value = ClValue::text("A&B".to_owned(), &mut b).unwrap();
    let args = [arg("MODE", value, &mut b)];
    assert_eq!(
        cl::build(&def, &args, 37, &mut b).unwrap_err().kind(),
        ErrorKind::InvalidValue
    );
}

#[test]
fn required_unknown_duplicate_repeat_and_shape_inputs_are_rejected() {
    let def = definition(&scalar("A", "CHAR", "Len='8'", 1, 2, ""));
    let mut b = budget();
    assert_eq!(
        cl::build(&def, &[], 37, &mut b).unwrap_err().kind(),
        ErrorKind::InvalidParameter
    );
    let x = ClValue::text("x".to_owned(), &mut b).unwrap();
    let args = [arg("B", x, &mut b)];
    assert_eq!(
        cl::build(&def, &args, 37, &mut b).unwrap_err().kind(),
        ErrorKind::InvalidParameter
    );
    // Supplying the required keyword isolates unknown-keyword rejection from missing-input rejection.
    let a = ClValue::text("a".to_owned(), &mut b).unwrap();
    let unknown = ClValue::text("b".to_owned(), &mut b).unwrap();
    let args = [arg("A", a, &mut b), arg("B", unknown, &mut b)];
    assert_eq!(
        cl::build(&def, &args, 37, &mut b).unwrap_err().kind(),
        ErrorKind::InvalidParameter
    );
    let x = ClValue::text("x".to_owned(), &mut b).unwrap();
    let y = ClValue::text("y".to_owned(), &mut b).unwrap();
    let args = [arg("A", x, &mut b), arg("A", y, &mut b)];
    assert_eq!(
        cl::build(&def, &args, 37, &mut b).unwrap_err().kind(),
        ErrorKind::InvalidParameter
    );
    let mut values = Vec::new();
    for _ in 0..3 {
        values.push(ClValue::text("x".to_owned(), &mut b).unwrap());
    }
    let list = ClValue::list(values, &mut b).unwrap();
    let args = [arg("A", list, &mut b)];
    assert_eq!(
        cl::build(&def, &args, 37, &mut b).unwrap_err().kind(),
        ErrorKind::InvalidParameter
    );
    let x = ClValue::integer(1, &mut b).unwrap();
    let args = [arg("A", x, &mut b)];
    assert_eq!(
        cl::build(&def, &args, 37, &mut b).unwrap_err().kind(),
        ErrorKind::InvalidValue
    );
}

#[test]
fn numeric_types_and_exact_decimal_precision_are_checked_without_float_casts() {
    let def = definition(
        &(scalar("SMALL", "INT2", "", 0, 1, "")
            + &scalar("BIG", "INT4", "", 0, 1, "")
            + &scalar("NUMBER", "DEC", "Len='5.2'", 0, 1, "")),
    );
    let mut b = budget();
    let a = ClValue::integer(-32768, &mut b).unwrap();
    let c = ClValue::integer(2147483647, &mut b).unwrap();
    let d = ClValue::decimal(Decimal::parse("-123.40".to_owned()).unwrap(), &mut b).unwrap();
    let args = [
        arg("NUMBER", d, &mut b),
        arg("SMALL", a, &mut b),
        arg("BIG", c, &mut b),
    ];
    assert!(
        cl::build(&def, &args, 37, &mut b).unwrap().expose_text()
            == "TESTLIB/SAMPLE SMALL(-32768) BIG(2147483647) NUMBER(-123.40)"
    );
    for (key, n) in [("SMALL", 32768), ("BIG", 2147483648), ("BIG", i64::MIN)] {
        let n = ClValue::integer(n, &mut b).unwrap();
        let args = [arg(key, n, &mut b)];
        assert_eq!(
            cl::build(&def, &args, 37, &mut b).unwrap_err().kind(),
            ErrorKind::InvalidValue
        );
    }
    for (text, expected) in [
        ("1234", ErrorKind::PrecisionOverflow),
        ("1.234", ErrorKind::InvalidDecimal),
    ] {
        let n = ClValue::decimal(Decimal::parse(text.to_owned()).unwrap(), &mut b).unwrap();
        let args = [arg("NUMBER", n, &mut b)];
        assert_eq!(
            cl::build(&def, &args, 37, &mut b).unwrap_err().kind(),
            expected
        );
    }
    let zero = ClValue::decimal(Decimal::parse("0".to_owned()).unwrap(), &mut b).unwrap();
    let args = [arg("NUMBER", zero, &mut b)];
    assert!(cl::build(&def, &args, 37, &mut b).is_ok());
}

#[test]
fn unknown_global_constraints_unsupported_types_and_missing_metadata_cannot_be_ignored() {
    let mut b = budget();
    for body in [
        "<Dep CtlKwd='A'/>",
        "<Future/>",
        "<Parm Kwd='A' Type='DATE' Min='0' Max='1' Rstd='NO'/>",
        "<Parm Kwd='A' Type='CHAR' Len='8' Max='1' Rstd='NO'/>",
        "<Parm Kwd='A' Type='CHAR' Len='8' Min='0' Max='1' Rstd='NO' CCSID='1200'/>",
        "<Parm Kwd='A' Type='CHAR' Len='8' Min='0' Max='1' CASE='MIXED' Rstd='NO'/>",
    ] {
        let def = definition(body);
        assert_eq!(
            cl::build(&def, &[], 37, &mut b).unwrap_err().kind(),
            ErrorKind::Unsupported
        );
    }
    let raw = "<QcdCLCmd><Cmd CmdName='SAMPLE' CmdLib='__LIBL'/></QcdCLCmd>";
    let xml = Document::parse(SecretBytes::new(raw.as_bytes().to_vec()), &mut b).unwrap();
    let def = CommandDefinition::parse(xml, &mut b).unwrap();
    assert!(cl::build(&def, &[], 37, &mut b).unwrap().expose_text() == "*LIBL/SAMPLE");
}

#[test]
fn character_width_uses_raw_encoding_and_preserves_unicode_without_automatic_case_changes() {
    let def = definition(&scalar("TEXT", "CHAR", "Len='4'", 0, 1, ""));
    let mut b = budget();
    let value = ClValue::text("😀".to_owned(), &mut b).unwrap();
    let args = [arg("TEXT", value, &mut b)];
    let built = cl::build(&def, &args, 1200, &mut b).unwrap();
    assert!(built.expose_text().contains("'😀'"));
    assert_eq!(
        built.encoded_len(),
        built.expose_text().encode_utf16().count() * 2
    );
    assert_eq!(
        cl::build(&def, &args, 37, &mut b).unwrap_err().kind(),
        ErrorKind::InvalidText
    );
    let small = definition(&scalar("TEXT", "CHAR", "Len='3'", 0, 1, ""));
    assert_eq!(
        cl::build(&small, &args, 1200, &mut b).unwrap_err().kind(),
        ErrorKind::InvalidWidth
    );
    let unicode = definition(
        "<Parm Kwd='TEXT' Type='CHAR' Len='4' Min='0' Max='1' Rstd='NO' AlwUnprt='YES'/>",
    );
    for value in ["\u{85}", "\u{feff}", "é"] {
        let value = ClValue::text(value.to_owned(), &mut b).unwrap();
        let args = [arg("TEXT", value, &mut b)];
        assert!(cl::build(&unicode, &args, 1208, &mut b).is_ok());
    }
}

#[test]
fn input_drop_depth_output_parenthesis_depth_and_storage_cost_are_bounded() {
    let mut b = budget();
    let mut value = ClValue::integer(1, &mut b).unwrap();
    for _ in 1..32 {
        value = ClValue::list(vec![value], &mut b).unwrap();
    }
    assert_eq!(value.depth(), 32);
    assert_eq!(
        ClValue::list(vec![value], &mut b).unwrap_err().kind(),
        ErrorKind::Limit
    );
    assert_eq!(
        ClValue::elements(Vec::new(), &mut b).unwrap_err().kind(),
        ErrorKind::InvalidValue
    );
    let mut low = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, 0)
            .unwrap(),
    );
    assert_eq!(
        ClValue::text("secret".to_owned(), &mut low)
            .unwrap_err()
            .kind(),
        ErrorKind::Limit
    );
    let mut low = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::ArrayElements, 0)
            .unwrap(),
    );
    assert_eq!(
        ClValue::integer(1, &mut low).unwrap_err().kind(),
        ErrorKind::Limit
    );
    for (levels, success) in [(3, true), (4, false)] {
        let mut children = "<Elem Type='INT2' Min='1' Max='1' Rstd='NO'/>".to_owned();
        let mut value = ClValue::integer(1, &mut b).unwrap();
        for _ in 0..levels {
            value = ClValue::elements(vec![value], &mut b).unwrap();
        }
        for _ in 1..levels {
            children = format!("<Elem Type='ELEM' Min='1' Max='1' Rstd='NO'>{children}</Elem>");
        }
        let def = definition(&scalar("TREE", "ELEM", "", 0, 1, &children));
        let args = [arg("TREE", value, &mut b)];
        let result = cl::build(&def, &args, 37, &mut b);
        assert_eq!(result.is_ok(), success);
        if let Err(error) = result {
            assert_eq!(error.kind(), ErrorKind::Limit);
        }
    }
}

#[test]
fn result_and_all_input_formatting_are_redacted_and_count_limits_precede_output_allocation() {
    let mut b = budget();
    let def = definition(&scalar("TEXT", "CHAR", "Len='100'", 0, 1, ""));
    let canary = "SYNTHETIC_SECRET";
    let value = ClValue::text(canary.to_owned(), &mut b).unwrap();
    assert!(!format!("{value:?} {value}").contains(canary));
    let args = [arg("TEXT", value, &mut b)];
    assert!(!format!("{:?} {}", args[0], args[0]).contains(canary));
    let built = cl::build(&def, &args, 37, &mut b).unwrap();
    assert!(!format!("{built:?} {built}").contains(canary));
    let units = built.expose_text().encode_utf16().count();
    let mut low = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::CommandUnits, units - 1)
            .unwrap(),
    );
    assert_eq!(
        cl::build(&def, &args, 37, &mut low).unwrap_err().kind(),
        ErrorKind::Limit
    );
    assert_eq!(low.used(Resource::TotalBytes), std::mem::size_of::<usize>());
    let mut exact = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::CommandUnits, units)
            .unwrap(),
    );
    assert!(cl::build(&def, &args, 37, &mut exact).is_ok());
}

#[test]
fn output_storage_and_temporary_metadata_are_precharged_at_exact_boundaries() {
    let mut b = budget();
    let def = definition(&scalar("TEXT", "CHAR", "Len='8'", 0, 1, ""));
    let value = ClValue::text("hello".to_owned(), &mut b).unwrap();
    let args = [arg("TEXT", value, &mut b)];
    let expected = "TESTLIB/SAMPLE TEXT('hello')";
    let bytes = expected.len() + std::mem::size_of::<usize>();
    for (cap, success) in [(bytes - 1, false), (bytes, true)] {
        let mut local = Budget::new(
            ProgramLimits::default()
                .with_limit(Resource::TotalBytes, cap)
                .unwrap(),
        );
        let result = cl::build(&def, &args, 37, &mut local);
        assert_eq!(result.is_ok(), success);
        if let Ok(result) = result {
            assert!(result.expose_text() == expected);
            assert_eq!(local.used(Resource::TotalBytes), bytes);
        } else {
            assert_eq!(
                local.used(Resource::TotalBytes),
                std::mem::size_of::<usize>()
            );
        }
    }
    let mut local = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::ArrayElements, 0)
            .unwrap(),
    );
    assert_eq!(
        cl::build(&def, &args, 37, &mut local).unwrap_err().kind(),
        ErrorKind::Limit
    );
    assert_eq!(local.used(Resource::TotalBytes), 0);
}

#[test]
fn qualifier_metadata_order_is_reversed_for_cl_and_never_inserts_missing_defaults() {
    let def = definition(&scalar(
        "OBJECT",
        "QUAL",
        "",
        0,
        1,
        "<Qual Type='NAME' Len='10' Min='1' Max='1' Rstd='NO'/><Qual Type='NAME' Len='10' Min='0' Max='1' Rstd='NO'><SpcVal><Value Val='*LIBL'/><Value Val='*CURLIB'/></SpcVal></Qual>",
    ));
    let mut b = budget();
    let library = ClValue::special("*LIBL".to_owned(), &mut b).unwrap();
    let object = ClValue::name("OBJECT".to_owned(), &mut b).unwrap();
    let value = ClValue::qualified(vec![library, object], &mut b).unwrap();
    let args = [arg("OBJECT", value, &mut b)];
    assert!(
        cl::build(&def, &args, 37, &mut b).unwrap().expose_text()
            == "TESTLIB/SAMPLE OBJECT(*LIBL/OBJECT)"
    );
    let object = ClValue::name("OBJECT".to_owned(), &mut b).unwrap();
    let value = ClValue::qualified(vec![object], &mut b).unwrap();
    let args = [arg("OBJECT", value, &mut b)];
    assert!(
        cl::build(&def, &args, 37, &mut b).unwrap().expose_text()
            == "TESTLIB/SAMPLE OBJECT(OBJECT)"
    );
    let literal = ClValue::name("LIBRARY".to_owned(), &mut b).unwrap();
    let object = ClValue::name("OBJECT".to_owned(), &mut b).unwrap();
    let value = ClValue::qualified(vec![literal, object], &mut b).unwrap();
    let args = [arg("OBJECT", value, &mut b)];
    assert!(
        cl::build(&def, &args, 37, &mut b).unwrap().expose_text()
            == "TESTLIB/SAMPLE OBJECT(LIBRARY/OBJECT)"
    );
}

#[test]
fn informational_and_inactive_metadata_are_not_unknown_host_validation() {
    let raw = "<QcdCLCmd DTDVersion='1.0'><Cmd CmdName='SAMPLE' CmdLib='TESTLIB' ExecBatch='YES' ChgCmdExit='NO' RtvCmdExit='NO' MaxPos='1' HlpID='opaque'><Parm Kwd='A' Type='CHAR' Len='8' Min='0' Max='1' Rstd='NO' Case='MONO' AlwUnprt='NO' AlwVar='YES' Expr='YES' Full='NO' DspInput='NO' KeyParm='NO' Choice='opaque' ChoicePgm='opaque' ChoiceLib='opaque' Dft='hostdefault' PmtCtl='opaque' PosNbr='1'><ChoicePgmText Text='opaque'/><ChoicePgmValues><Value Val='DYNAMIC'/></ChoicePgmValues></Parm></Cmd></QcdCLCmd>";
    let mut b = budget();
    let xml = Document::parse(SecretBytes::new(raw.as_bytes().to_vec()), &mut b).unwrap();
    let def = CommandDefinition::parse(xml, &mut b).unwrap();
    assert_eq!(
        def.parameters().next().unwrap().letter_case(),
        Some(ts5250_hostserver::program::definition::LetterCase::Mono)
    );
    assert_eq!(
        def.parameters().next().unwrap().allow_unprintable(),
        Some(false)
    );
    let value = ClValue::text("mixed".to_owned(), &mut b).unwrap();
    let args = [arg("A", value, &mut b)];
    assert!(
        cl::build(&def, &args, 37, &mut b).unwrap().expose_text() == "TESTLIB/SAMPLE A('mixed')"
    );
    assert!(cl::build(&def, &[], 37, &mut b).unwrap().expose_text() == "TESTLIB/SAMPLE");
    for (from, to) in [
        ("DTDVersion='1.0'", "DTDVersion='2.0'"),
        ("ChgCmdExit='NO'", "ChgCmdExit='YES'"),
        ("Full='NO'", "Full='YES'"),
        ("Case='MONO'", "Case='FUTURE'"),
    ] {
        let changed = raw.replace(from, to);
        let xml = Document::parse(SecretBytes::new(changed.into_bytes()), &mut b).unwrap();
        let changed = CommandDefinition::parse(xml, &mut b).unwrap();
        assert_eq!(
            cl::build(&changed, &args, 37, &mut b).unwrap_err().kind(),
            ErrorKind::Unsupported
        );
    }
    let restricted = raw.replace("Rstd='NO'", "Rstd='YES'");
    let xml = Document::parse(SecretBytes::new(restricted.into_bytes()), &mut b).unwrap();
    let restricted = CommandDefinition::parse(xml, &mut b).unwrap();
    let value = ClValue::special("DYNAMIC".to_owned(), &mut b).unwrap();
    let args = [arg("A", value, &mut b)];
    assert_eq!(
        cl::build(&restricted, &args, 37, &mut b)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidValue
    );
}

#[test]
fn cl_name_domain_and_decimal_domain_are_distinct_from_object_and_program_values() {
    let mut b = budget();
    let def = definition(&scalar("NAME", "NAME", "Len='256'", 0, 1, ""));
    let name = format!("A.{}", "Z".repeat(254));
    let value = ClValue::name(name.clone(), &mut b).unwrap();
    let args = [arg("NAME", value, &mut b)];
    assert!(
        cl::build(&def, &args, 37, &mut b)
            .unwrap()
            .expose_text()
            .contains(&name)
    );
    assert_eq!(
        ClValue::name("A".repeat(257), &mut b).unwrap_err().kind(),
        ErrorKind::InvalidName
    );
    let def = definition(&scalar("NUMBER", "DEC", "Len='24.9'", 0, 1, ""));
    let value = ClValue::decimal(
        Decimal::parse("123456789012345.123456789".to_owned()).unwrap(),
        &mut b,
    )
    .unwrap();
    let args = [arg("NUMBER", value, &mut b)];
    assert!(cl::build(&def, &args, 37, &mut b).is_ok());
    let def = definition(&scalar("NUMBER", "DEC", "Len='5'", 0, 1, ""));
    let value = ClValue::decimal(Decimal::parse("12345".to_owned()).unwrap(), &mut b).unwrap();
    let args = [arg("NUMBER", value, &mut b)];
    assert!(cl::build(&def, &args, 37, &mut b).is_ok());
    for len in ["Len='25.9'", "Len='24.10'"] {
        let def = definition(&scalar("NUMBER", "DEC", len, 0, 1, ""));
        assert_eq!(
            cl::build(&def, &args, 37, &mut b).unwrap_err().kind(),
            ErrorKind::Unsupported
        );
    }
}

#[test]
fn allowed_controls_remain_literal_while_missing_and_sbcs_denied_controls_are_distinct() {
    let mut b = budget();
    let yes = definition(
        "<Parm Kwd='TEXT' Type='CHAR' Len='40' Min='0' Max='1' Rstd='NO' AlwUnprt='YES'/>",
    );
    let no = definition(
        "<Parm Kwd='TEXT' Type='CHAR' Len='40' Min='0' Max='1' Rstd='NO' AlwUnprt='NO'/>",
    );
    let missing = definition(&scalar("TEXT", "CHAR", "Len='40'", 0, 1, ""));
    for text in [
        "lower'paren()",
        "tab\tvalue",
        "line\nvalue",
        "carriage\rvalue",
        "control\u{1}value",
        "delete\u{7f}value",
    ] {
        let value = ClValue::text(text.to_owned(), &mut b).unwrap();
        let args = [arg("TEXT", value, &mut b)];
        let built = cl::build(&yes, &args, 37, &mut b).unwrap();
        for ccsid in [1200, 1208, 939] {
            assert!(cl::build(&yes, &args, ccsid, &mut b).is_ok());
        }
        let quoted = text.replace('\'', "''");
        assert!(built.expose_text() == format!("TESTLIB/SAMPLE TEXT('{quoted}')"));
        if text.chars().any(char::is_control) {
            assert_eq!(
                cl::build(&missing, &args, 37, &mut b).unwrap_err().kind(),
                ErrorKind::Unsupported
            );
            assert_eq!(
                cl::build(&no, &args, 37, &mut b).unwrap_err().kind(),
                ErrorKind::InvalidValue
            );
        }
    }
    let value = ClValue::text("printable".to_owned(), &mut b).unwrap();
    let args = [arg("TEXT", value, &mut b)];
    assert!(cl::build(&no, &args, 37, &mut b).is_ok());
    for ccsid in [1208, 1200, 939] {
        assert_eq!(
            cl::build(&no, &args, ccsid, &mut b).unwrap_err().kind(),
            ErrorKind::Unsupported
        );
    }
    let value = ClValue::text("\u{85}".to_owned(), &mut b).unwrap();
    let args = [arg("TEXT", value, &mut b)];
    assert_eq!(
        cl::build(&missing, &args, 37, &mut b).unwrap_err().kind(),
        ErrorKind::Unsupported
    );
    assert!(cl::build(&yes, &args, 37, &mut b).is_ok());
    assert_eq!(
        ClValue::text("a\0b".to_owned(), &mut b).unwrap_err().kind(),
        ErrorKind::InvalidValue
    );
}

/// A caller may reserve spare storage before transferring exact digits; retained bytes are not the digit count.
#[test]
fn decimal_retained_capacity_is_admitted_before_publishing_a_cl_value() {
    fn owned(requested: usize) -> (Decimal, usize) {
        let mut digits = Vec::with_capacity(requested);
        digits.push(7);
        let capacity = digits.capacity();
        (Decimal::new(false, digits, 0).unwrap(), capacity)
    }
    for requested in [64, 1 << 20] {
        let (value, capacity) = owned(requested);
        assert!(capacity > value.expose_digits().len());
        let limits = ProgramLimits::default()
            .with_limit(Resource::TotalBytes, capacity - 1)
            .unwrap();
        let mut rejected = Budget::new(limits);
        assert_eq!(
            ClValue::decimal(value, &mut rejected).unwrap_err().kind(),
            ErrorKind::Limit
        );
        assert_eq!(rejected.used(Resource::TotalBytes), 0);
        assert_eq!(rejected.used(Resource::ArrayElements), 0);
        let (value, capacity) = owned(requested);
        let limits = ProgramLimits::default()
            .with_limit(Resource::TotalBytes, capacity)
            .unwrap();
        let mut accepted = Budget::new(limits);
        let value = ClValue::decimal(value, &mut accepted).unwrap();
        assert_eq!(accepted.used(Resource::TotalBytes), capacity);
        assert_eq!(accepted.used(Resource::ArrayElements), 1);
        assert_eq!(value.depth(), 1);
    }
}
