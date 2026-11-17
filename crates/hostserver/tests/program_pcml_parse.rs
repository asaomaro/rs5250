use ts5250_hostserver::{
    program::{
        error::{ErrorKind, ProgramError},
        limits::{Budget, ProgramLimits, Resource},
        pcml::{
            DataType, Dimension, ElementKind, OffsetFrom, PassBy, PcmlSchema, ReturnValue, Trim,
            Usage, Version,
        },
        xml::Document,
    },
    secret::SecretBytes,
};

/// Independently authored XML, never a vendor DTD/document or a host response.
fn parse(text: &str) -> Result<PcmlSchema, ProgramError> {
    let mut budget = Budget::new(ProgramLimits::default());
    let document = Document::parse(SecretBytes::new(text.as_bytes().to_vec()), &mut budget)?;
    PcmlSchema::parse(document, &mut budget)
}
/// Give a single synthetic program a version-specific child without introducing defaults.
fn program(version: u8, attributes: &str, child: &str) -> String {
    format!(
        "<pcml version='{version}.0'><program name='lowerName' {attributes}>{child}</program></pcml>"
    )
}
/// Assert a fixed classification without exposing any input on failure.
fn rejected(text: &str, expected: ErrorKind) {
    match parse(text) {
        Ok(_) => panic!("unexpected parse success"),
        Err(e) => assert_eq!(e.kind(), expected),
    }
}

#[test]
fn seven_types_versions_and_original_xml_owner_are_preserved() {
    for (version, expected) in [
        (1, Version::V1),
        (2, Version::V2),
        (3, Version::V3),
        (4, Version::V4),
    ] {
        let source = program(
            version,
            "",
            "<data type='char'/><data type='int'/><data type='packed'/><data type='zoned'/><data type='float'/><data type='byte'/><data type='struct' struct='Reusable'/>",
        );
        let mut budget = Budget::new(ProgramLimits::default());
        let raw =
            Document::parse(SecretBytes::new(source.as_bytes().to_vec()), &mut budget).unwrap();
        let pointer = raw.expose_raw().as_ptr();
        let schema = PcmlSchema::parse(raw, &mut budget).unwrap();
        assert_eq!(schema.document().expose_raw().as_ptr(), pointer);
        assert!(schema.document().expose_raw() == source.as_bytes());
        assert_eq!(schema.version(), expected);
        let kinds: Vec<_> = schema
            .programs()
            .next()
            .unwrap()
            .children()
            .map(|n| n.data_type())
            .collect();
        assert_eq!(
            kinds,
            vec![
                Some(DataType::Char),
                Some(DataType::Int),
                Some(DataType::Packed),
                Some(DataType::Zoned),
                Some(DataType::Float),
                Some(DataType::Byte),
                Some(DataType::Struct)
            ]
        );
    }
}

#[test]
fn nested_structs_anonymous_data_symbols_and_borrowed_metadata_have_stable_identity() {
    let source = "<pcml version='4.0'>\n<struct name='模板' usage='inherit' minvrm='V7R1M0' maxvrm='V7R5M0'><struct name='inner'><data name='' type='int'/></struct></struct><program name='long_lower_symbol_123' path='/synthetic/path' parseorder='b a'><data type='char' init='secret&amp;value'/><struct name='local'><data name='éclair' type='byte'/></struct></program></pcml>";
    let schema = parse(source).unwrap();
    assert!(parse("<pcml version='4.0'><program name='a/b%c'/></pcml>").is_ok());
    let top = schema.root().children().next().unwrap();
    assert_eq!(top.kind(), ElementKind::Struct);
    assert!(top.expose_name() == Some("模板"));
    let empty = top.children().next().unwrap().children().next().unwrap();
    assert!(empty.expose_name() == Some(""));
    let p = schema.programs().next().unwrap();
    assert!(p.expose_attribute("path") == Some("/synthetic/path"));
    assert!(p.expose_attribute("parseorder") == Some("b a"));
    assert!(top.expose_attribute("minvrm") == Some("V7R1M0"));
    assert_eq!(top.usage(), Some(Usage::Inherit));
    let anonymous = p.children().next().unwrap();
    assert_eq!(anonymous.expose_name(), None);
    assert!(anonymous.expose_attribute("init") == Some("secret&value"));
    assert!(anonymous.index() != empty.index());
    assert_eq!(anonymous.parent().unwrap().index(), p.index());
    assert!(
        schema.node(anonymous.index()).unwrap().xml().expose_raw() == anonymous.xml().expose_raw()
    );
    assert!(schema.node(schema.document().node_count()).is_none());
}

#[test]
fn explicit_metadata_distinguishes_absence_zero_literals_references_and_ancestor_origins() {
    let schema=parse(&program(4,"entrypoint='privateProc' returnvalue='integer' threadsafe='false' epccsid='1208'", "<data name='n' type='int' count='0' length='4294967295' precision='0' ccsid='ccsidNode' offset='parent.position' offsetfrom='-1' outputsize='capacity' usage='output' passby='value' trim='none' chartype='onebyte'/><data type='char' offsetfrom='ancestor'/>")).unwrap();
    let p = schema.programs().next().unwrap();
    assert_eq!(p.usage(), None);
    assert_eq!(p.return_value(), Some(ReturnValue::Integer));
    assert_eq!(p.threadsafe(), Some(false));
    assert_eq!(p.epccsid(), Some(1208));
    let n = p.children().next().unwrap();
    assert_eq!(n.count(), Some(Dimension::Literal(0)));
    assert!(n.length() == Some(Dimension::Reference("4294967295")));
    assert!(n.ccsid() == Some(Dimension::Reference("ccsidNode")));
    assert!(n.offset() == Some(Dimension::Reference("parent.position")));
    assert!(n.output_size() == Some(Dimension::Reference("capacity")));
    assert_eq!(n.offset_from(), Some(OffsetFrom::Literal(-1)));
    assert_eq!(n.precision(), Some(0));
    assert_eq!(n.pass_by(), Some(PassBy::Value));
    assert_eq!(n.usage(), Some(Usage::Output));
    assert_eq!(n.trim(), Some(Trim::None));
    let absent = p.children().nth(1).unwrap();
    assert!(absent.offset_from() == Some(OffsetFrom::Ancestor("ancestor")));
    assert_eq!(absent.usage(), None);
    assert_eq!(absent.count(), None);
    assert_eq!(absent.precision(), None);
    assert_eq!(absent.trim(), None);
    assert_eq!(absent.pass_by(), None);
}

#[test]
fn edition_gates_and_closed_enum_values_are_checked_without_defaults() {
    for (minimum, attribute) in [
        (2, "entrypoint='p'"),
        (2, "returnvalue='void'"),
        (3, "threadsafe='false'"),
        (4, "epccsid='37'"),
    ] {
        for v in 1..=4 {
            let text = program(v, attribute, "");
            if v < minimum {
                rejected(&text, ErrorKind::Unsupported);
            } else {
                assert!(parse(&text).is_ok());
            }
        }
    }
    for attribute in [
        "passby='reference'",
        "trim='right'",
        "trim='left'",
        "trim='both'",
        "chartype='onebyte'",
    ] {
        let min = if attribute.starts_with("passby") {
            2
        } else {
            4
        };
        for v in 1..=4 {
            let child = format!("<data type='char' {attribute}/>");
            let text = program(v, "", &child);
            if v < min {
                rejected(&text, ErrorKind::Unsupported);
            } else {
                assert!(parse(&text).is_ok());
            }
        }
    }
    for attr in ["threadsafe='maybe'", "returnvalue='other'"] {
        rejected(&program(4, attr, ""), ErrorKind::InvalidPcml);
    }
    for attr in [
        "usage='in'",
        "passby='copy'",
        "trim='all'",
        "chartype='other'",
    ] {
        rejected(
            &program(4, "", &format!("<data type='char' {attr}/>")),
            ErrorKind::InvalidPcml,
        );
    }
    rejected(&program(4, "threadsafe='true'", ""), ErrorKind::Unsupported);
    rejected(
        &program(4, "", "<data type='char' chartype='twobyte'/>"),
        ErrorKind::Unsupported,
    );
    rejected(
        &program(
            4,
            "",
            "<struct name='s'><data type='char' passby='reference'/></struct>",
        ),
        ErrorKind::InvalidPcml,
    );
}

#[test]
fn grammar_required_attributes_symbol_rules_and_numeric_syntax_reject_malformed_documents() {
    for text in [
        "<pcml/>",
        "<pcml version='4.0'/>",
        "<pcml version='4.0'><program/></pcml>",
        "<pcml version='4.0'><struct name='s'/></pcml>",
        "<pcml version='4.0'><data type='int'/></pcml>",
        "<pcml version='4.0'><program name='p'><program name='q'/></program></pcml>",
        "<pcml version='4.0'><program name='p'><data/></program></pcml>",
        "<pcml version='4.0'><program name='p'><data type='char'><data type='char'/></data></program></pcml>",
        "<pcml version='4.0'><program name='p'>text</program></pcml>",
    ] {
        rejected(text, ErrorKind::InvalidPcml);
    }
    for name in [
        "%bad",
        "/bad",
        "\\bad",
        ":bad",
        "[bad",
        "has.dot",
        "has space",
    ] {
        rejected(
            &format!("<pcml version='4.0'><program name='{name}'/></pcml>"),
            ErrorKind::InvalidPcml,
        );
    }
    for attr in ["count='-1'", "precision='4294967296'", "precision='scale'"] {
        rejected(
            &program(4, "", &format!("<data type='int' {attr}/>")),
            ErrorKind::InvalidPcml,
        );
    }
    // Width/precision/duplicate/scope semantics are intentionally not established by this parser.
    assert!(parse(&program(4,"","<data name='n' type='int' length='1' precision='999'/><data name='n' type='struct' struct='missing'/> ")).is_ok());
}

#[test]
fn unsupported_features_are_not_ignored_and_xml_security_still_uses_the_shared_reader() {
    rejected(
        "<p:pcml xmlns:p='urn:synthetic' version='4.0'><program name='p'/></p:pcml>",
        ErrorKind::Unsupported,
    );
    for text in [
        "<pcml version='5.0'><program name='p'/></pcml>",
        "<pcml version='4.0' xmlns='urn:x'><program name='p'/></pcml>",
        "<pcml version='4.0'><future/></pcml>",
    ] {
        rejected(text, ErrorKind::Unsupported);
    }
    for data in [
        "<data type='date'/>",
        "<data type='varchar'/>",
        "<data type='int' bidi='x'/>",
        "<data type='char' dateformat='x'/>",
        "<data type='char' future='x'/>",
    ] {
        rejected(&program(4, "", data), ErrorKind::Unsupported);
    }
    for text in [
        "<!DOCTYPE pcml [<!ENTITY x SYSTEM 'file:///not-read'>]><pcml version='4.0'><program name='p'/></pcml>",
        "<?p x?><pcml version='4.0'><program name='p'/></pcml>",
        "<pcml version='4.0'><program name='p'><![CDATA[x]]></program></pcml>",
        "<pcml version='4.0' version='4.0'><program name='p'/></pcml>",
        "<pcml version='4.0'><program name='p'>&unknown;</program></pcml>",
    ] {
        assert!(parse(text).is_err());
    }
}

#[test]
fn typed_metadata_is_precharged_exactly_once_and_late_failure_allocates_no_schema_arena() {
    let text = program(4, "", "<data type='char' count='2'/>");
    let mut baseline = Budget::new(ProgramLimits::default());
    let doc = Document::parse(SecretBytes::new(text.as_bytes().to_vec()), &mut baseline).unwrap();
    let xml_cost = baseline.used(Resource::TotalBytes);
    let _schema = PcmlSchema::parse(doc, &mut baseline).unwrap();
    let full_cost = baseline.used(Resource::TotalBytes);
    assert!(full_cost > xml_cost);
    for (cap, success) in [(full_cost, true), (full_cost - 1, false)] {
        let mut budget = Budget::new(
            ProgramLimits::default()
                .with_limit(Resource::TotalBytes, cap)
                .unwrap(),
        );
        let document =
            Document::parse(SecretBytes::new(text.as_bytes().to_vec()), &mut budget).unwrap();
        assert_eq!(PcmlSchema::parse(document, &mut budget).is_ok(), success);
        assert_eq!(
            budget.used(Resource::TotalBytes),
            if success { full_cost } else { xml_cost }
        );
    }
    let bad = program(4, "", "<data type='char'/><data type='future'/>");
    let mut budget = Budget::new(ProgramLimits::default());
    let document = Document::parse(SecretBytes::new(bad.as_bytes().to_vec()), &mut budget).unwrap();
    let before = budget.used(Resource::TotalBytes);
    assert!(PcmlSchema::parse(document, &mut budget).is_err());
    assert_eq!(budget.used(Resource::TotalBytes), before);
}

#[test]
fn shared_xml_lower_caps_depth_nodes_attributes_and_expanded_values_apply_before_pcml() {
    let text = program(
        4,
        "",
        "<struct name='s'><data type='char' name='v'/></struct>",
    );
    let mut budget = Budget::new(ProgramLimits::default());
    let document =
        Document::parse(SecretBytes::new(text.as_bytes().to_vec()), &mut budget).unwrap();
    let boundaries = [
        (Resource::XmlBytes, text.len()),
        (Resource::XmlNodes, document.node_count()),
        (Resource::XmlAttributes, 2),
        (Resource::XmlDepth, 4),
        (
            Resource::ExpandedValueBytes,
            document.expanded_value_bytes(),
        ),
    ];
    for (r, exact) in boundaries {
        for (cap, success) in [(exact, true), (exact - 1, false)] {
            let limits = ProgramLimits::default().with_limit(r, cap).unwrap();
            let mut budget = Budget::new(limits);
            let result = Document::parse(SecretBytes::new(text.as_bytes().to_vec()), &mut budget)
                .and_then(|d| PcmlSchema::parse(d, &mut budget));
            assert_eq!(result.is_ok(), success, "resource {r:?}");
        }
    }
}

#[test]
fn implicit_formatting_redacts_schema_nodes_and_reference_views() {
    let source = program(
        4,
        "path='private-canary-path'",
        "<data name='canary-name' type='char' init='canary-value' count='canary-ref' offsetfrom='canary-ancestor'/>",
    );
    let schema = parse(&source).unwrap();
    let node = schema.programs().next().unwrap().children().next().unwrap();
    let output = format!(
        "{schema:?} {schema} {node:?} {node} {:?} {} {:?} {}",
        node.count().unwrap(),
        node.count().unwrap(),
        node.offset_from().unwrap(),
        node.offset_from().unwrap()
    );
    for forbidden in [
        "private-canary-path",
        "canary-name",
        "canary-value",
        "canary-ref",
        "canary-ancestor",
    ] {
        assert!(!output.contains(forbidden));
    }
    assert_eq!(
        ProgramError::new(ErrorKind::InvalidPcml).to_string(),
        "invalid_pcml"
    );
}
