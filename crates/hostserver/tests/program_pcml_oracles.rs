//! Independently authored constructor cases; observed vendor XML/DTD is never a fixture.
use ts5250_hostserver::{
    program::{
        error::{ErrorKind, ProgramError},
        limits::{Budget, ProgramLimits},
        pcml::PcmlSchema,
        xml::Document,
    },
    secret::SecretBytes,
};
fn parse(xml: &str) -> Result<PcmlSchema, ProgramError> {
    let mut budget = Budget::new(ProgramLimits::default());
    let document = Document::parse(SecretBytes::new(xml.as_bytes().to_vec()), &mut budget)?;
    PcmlSchema::parse(document, &mut budget)
}
fn program(version: &str, attributes: &str, child: &str) -> String {
    format!(
        "<pcml version='{version}'><program name='p' path='/QSYS.LIB/TEST.SRVPGM' {attributes}>{child}</program></pcml>"
    )
}
fn data(name: Option<&str>, extra: &str) -> String {
    let name = name.map(|n| format!("name='{n}' ")).unwrap_or_default();
    format!("<data {name}type='int' length='4' {extra}/>")
}
/// ACS recognizes BMP decimal digits as integer metadata, while supplementary digits remain symbols.
#[test]
fn source_bmp_numeric_metadata_is_not_bound_to_a_same_named_reference() {
    use ts5250_hostserver::program::pcml::{Dimension, OffsetFrom};
    for token in ["١", "１", "+١", "-٠"] {
        let schema = parse(&program(
            "4.0",
            "",
            &data(Some("v"), &format!("count='{token}'")),
        ))
        .unwrap();
        let node = schema.programs().next().unwrap().children().next().unwrap();
        assert!(matches!(node.count(), Some(Dimension::Literal(_))));
        assert_eq!(node.expose_attribute("count"), Some(token));
    }
    for token in ["١", "１"] {
        let schema = parse(&program(
            "4.0",
            "",
            &data(Some("v"), &format!("offsetfrom='{token}' precision='٣١'")),
        ))
        .unwrap();
        let node = schema.programs().next().unwrap().children().next().unwrap();
        assert!(node.offset_from() == Some(OffsetFrom::Literal(1)));
        assert_eq!(node.precision(), Some(31));
    }
    let schema = parse(&program("4.0", "", &data(Some("v"), "count='𝟙'"))).unwrap();
    let node = schema.programs().next().unwrap().children().next().unwrap();
    assert!(node.count() == Some(Dimension::Reference("𝟙")));
}

/// Strict XML enumeration validation runs before setter defaults; CDATA blanks have a different contract.
#[test]
fn source_empty_enum_attributes_are_rejected_before_their_setter_defaults() {
    for attribute in ["usage=''", "passby=''", "trim=''", "chartype=''"] {
        assert_eq!(
            parse(&program("4.0", "", &data(Some("v"), attribute)))
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidPcml
        );
    }
    for attribute in ["returnvalue=''", "threadsafe=''"] {
        assert_eq!(
            parse(&program("4.0", attribute, &data(Some("v"), "")))
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidPcml
        );
    }
    for attribute in ["entrypoint=''", "epccsid=''", "parseorder=''"] {
        assert!(parse(&program("4.0", attribute, &data(Some("v"), ""))).is_ok());
    }
    assert!(parse(&program("4.0", "", &data(Some("v"), "struct=''"))).is_ok());
}
/// Actual ACS strict constructors agreed in two fresh JVMs; twobyte remains native Unsupported by design.
#[test]
fn source_constructor_name_shape_and_version_boundaries_have_independent_native_oracles() {
    for (name, accepted) in [
        (None, true),
        (Some(""), true),
        (Some("ASCII"), true),
        (Some("Δ"), true),
        (Some("a/b"), true),
        (Some("a%"), true),
        (Some("a.b"), false),
        (Some("a b"), false),
        (Some("%a"), false),
        (Some("/a"), false),
        (Some(":a"), false),
        (Some("[a"), false),
    ] {
        let xml = program("4.0", "", &data(name, ""));
        match parse(&xml) {
            Ok(schema) => {
                assert!(accepted);
                assert!(schema.document().expose_raw() == xml.as_bytes());
            }
            Err(error) => {
                assert!(!accepted);
                assert_eq!(error.kind(), ErrorKind::InvalidPcml);
            }
        }
    }
    for (version, attribute, accepted) in [
        ("1.0", "entrypoint='f'", false),
        ("2.0", "entrypoint='f'", true),
        ("1.0", "returnvalue='integer'", false),
        ("2.0", "returnvalue='integer'", true),
        ("2.0", "threadsafe='false'", false),
        ("3.0", "threadsafe='false'", true),
        ("3.0", "epccsid='37'", false),
        ("4.0", "epccsid='37'", true),
    ] {
        assert_eq!(
            parse(&program(version, attribute, &data(Some("v"), ""))).is_ok(),
            accepted
        );
    }
    for (version, child, accepted) in [
        ("1.0", data(Some("v"), "passby='value'"), false),
        ("2.0", data(Some("v"), "passby='value'"), true),
        (
            "2.0",
            format!(
                "<struct name='s'>{}</struct>",
                data(Some("v"), "passby='reference'")
            ),
            false,
        ),
        (
            "3.0",
            "<data name='v' type='char' length='4' trim='none'/>".into(),
            false,
        ),
        (
            "4.0",
            "<data name='v' type='char' length='4' trim='none'/>".into(),
            true,
        ),
        (
            "3.0",
            "<data name='v' type='char' length='4' chartype='onebyte'/>".into(),
            false,
        ),
        (
            "4.0",
            "<data name='v' type='char' length='4' chartype='onebyte'/>".into(),
            true,
        ),
    ] {
        assert_eq!(parse(&program(version, "", &child)).is_ok(), accepted);
    }
    let unsupported = program(
        "4.0",
        "",
        "<data name='v' type='char' length='4' chartype='twobyte'/>",
    );
    assert_eq!(
        parse(&unsupported).unwrap_err().kind(),
        ErrorKind::Unsupported
    );
    for (xml, accepted) in [
        ("<pcml version='4.0'/>".to_owned(), false),
        (program("4.0", "", ""), true),
        (program("4.0", "", "<struct name='s'/>"), false),
    ] {
        assert_eq!(parse(&xml).is_ok(), accepted);
    }
}

/// Presence is required for declaration names; empty values remain lexical metadata for the compiler.
#[test]
fn source_program_attribute_placement_and_empty_declaration_names_are_preserved() {
    for attribute in ["usage='input'", "minvrm='V7R1M0'", "maxvrm='V7R5M0'"] {
        assert_eq!(
            parse(&program("4.0", attribute, &data(Some("v"), "")))
                .unwrap_err()
                .kind(),
            ErrorKind::Unsupported
        );
    }
    assert!(parse("<pcml version='4.0'><program name=''><data name='v' type='int' length='4'/></program></pcml>").is_ok());
    assert!(parse("<pcml version='4.0'><struct name=''><data name='v' type='int' length='4'/></struct><program name='p'/></pcml>").is_ok());
}
/// Whole signed-int recognition precedes name resolution; a numeric-looking symbol remains a valid reference.
#[test]
fn source_numeric_tokens_blank_defaults_and_numeric_looking_references_are_not_reinterpreted() {
    use ts5250_hostserver::program::pcml::{Dimension, OffsetFrom};
    for (token, expected) in [("+1", 1), ("-0", 0), ("", 0)] {
        let schema = parse(&program(
            "4.0",
            "",
            &data(Some("v"), &format!("count='{token}'")),
        ))
        .unwrap();
        assert_eq!(
            schema
                .programs()
                .next()
                .unwrap()
                .children()
                .next()
                .unwrap()
                .count(),
            Some(Dimension::Literal(expected))
        );
    }
    for symbol in ["12x", "2147483648", "4294967296"] {
        let body = format!(
            "<data name='{symbol}' type='int' length='4' init='1'/><data name='v' type='byte' length='{symbol}'/>"
        );
        let schema = parse(&program("4.0", "", &body)).unwrap();
        assert!(
            schema
                .programs()
                .next()
                .unwrap()
                .children()
                .last()
                .unwrap()
                .length()
                == Some(Dimension::Reference(symbol))
        );
    }
    for attribute in [
        "offset=''",
        "ccsid=''",
        "precision=''",
        "offsetfrom=''",
        "outputsize=''",
        "ccsid='+37'",
        "precision='+31'",
    ] {
        assert!(parse(&program("4.0", "", &data(Some("v"), attribute))).is_ok());
    }
    let blank = parse(&program(
        "4.0",
        "",
        &data(
            Some("v"),
            "offset='' ccsid='' precision='' offsetfrom='' outputsize=''",
        ),
    ))
    .unwrap();
    let v = blank.programs().next().unwrap().children().next().unwrap();
    assert_eq!(v.offset(), Some(Dimension::Literal(0)));
    assert_eq!(v.ccsid(), Some(Dimension::Literal(0)));
    assert_eq!(v.precision(), Some(0));
    assert_eq!(v.offset_from(), Some(OffsetFrom::Literal(-1)));
    assert_eq!(v.output_size(), Some(Dimension::Literal(0)));
    for attribute in ["epccsid=''", "entrypoint=''"] {
        assert!(parse(&program("1.0", attribute, &data(Some("v"), ""))).is_ok());
    }
    assert!(parse(&program("4.0", "", &data(Some("v"), ""))).is_ok());
}

/// Source-PCML data is EMPTY; ignored markup cannot silently enlarge the accepted content model.
#[test]
fn source_empty_data_content_model_rejects_even_ignored_markup() {
    for content in [" ", "\n", "&#32;", "<!--synthetic-->"] {
        let child = format!("<data name='v' type='int' length='4'>{content}</data>");
        assert_eq!(
            parse(&program("4.0", "", &child)).unwrap_err().kind(),
            ErrorKind::InvalidPcml
        );
    }
    assert!(
        parse(&program(
            "4.0",
            "",
            "<data name='v' type='int' length='4'></data>"
        ))
        .is_ok()
    );
    assert!(parse(&program("4.0", "", &data(Some("v"), ""))).is_ok());
}
