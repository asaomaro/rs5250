use ts5250_hostserver::{
    program::{
        definition::{AttributeRole, CommandDefinition, ElementKind, Length, ValueType},
        error::{ErrorKind, ProgramError},
        limits::{Budget, ProgramLimits, Resource},
        xml::Document,
    },
    secret::SecretBytes,
};
/// All CDML below is independently authored; no vendor prompts or observed XML is embedded.
fn document(text: &str, budget: &mut Budget) -> Result<Document, ProgramError> {
    Document::parse(SecretBytes::new(text.as_bytes().to_vec()), budget)
}
/// Keep the same cumulative owner budget through XML and typed definition admission.
fn parse(text: &str) -> Result<CommandDefinition, ProgramError> {
    let mut budget = Budget::new(ProgramLimits::default());
    CommandDefinition::parse(document(text, &mut budget)?, &mut budget)
}
/// Construct only a synthetic native target around test-specific child metadata.
fn command(children: &str) -> String {
    format!("<QcdCLCmd><Cmd CmdName='SAMPLE' CmdLib='TESTLIB'>{children}</Cmd></QcdCLCmd>")
}

#[test]
fn nested_tree_known_metadata_and_values_preserve_host_order_and_original_owner() {
    let text = "<QcdCLCmd DTDVersion='synthetic'><Cmd CmdName='SAMPLE' CmdLib='TESTLIB' CCSID='37' Prompt='private prompt'>\n<Parm Kwd='SECOND' Type='ELEM' Min='0' Max='4'><Elem Type='ELEM'><Elem Type='QUAL'><Qual Type='NAME' Len='10'/><Qual Type='CHAR' Len='8'><SpcVal><Value Val='*ALL' MapTo='mapped&amp;value'/></SpcVal></Qual></Elem></Elem></Parm><Parm Kwd='FIRST' Type='DEC' Len='7.4' Rstd='YES'><SngVal><Value Val='*ZERO'/></SngVal><Values><Value Val='0'/></Values><ChoicePgmText Text='opaque choice'/><ChoicePgmValues><Value Val='1'/></ChoicePgmValues></Parm></Cmd></QcdCLCmd>";
    let mut budget = Budget::new(ProgramLimits::default());
    let raw = document(text, &mut budget).unwrap();
    let ptr = raw.expose_raw().as_ptr();
    let definition = CommandDefinition::parse(raw, &mut budget).unwrap();
    assert_eq!(definition.document().expose_raw().as_ptr(), ptr);
    assert!(definition.document().expose_raw() == text.as_bytes());
    assert!(definition.expose_command_name() == "SAMPLE");
    assert!(definition.expose_command_library() == "TESTLIB");
    assert_eq!(definition.command().ccsid(), Some(37));
    assert_eq!(
        definition.command().attribute_role("Prompt"),
        AttributeRole::Informational
    );
    let mut parameters = definition.parameters();
    let second = parameters.next().unwrap();
    let first = parameters.next().unwrap();
    assert!(parameters.next().is_none());
    assert!(second.expose_keyword() == Some("SECOND"));
    assert!(first.expose_keyword() == Some("FIRST"));
    assert_eq!(second.minimum(), Some(0));
    assert_eq!(second.maximum(), Some(4));
    assert_eq!(second.length(), None);
    assert_eq!(
        first.length(),
        Some(Length {
            units: 7,
            scale: Some(4)
        })
    );
    assert_eq!(first.restricted(), Some(true));
    let nested = second.children().next().unwrap().children().next().unwrap();
    let qual = nested.children().nth(1).unwrap();
    assert_eq!(qual.kind(), ElementKind::Qualifier);
    let value = qual.children().next().unwrap().children().next().unwrap();
    assert!(value.expose_value() == Some("*ALL"));
    assert!(value.expose_mapping() == Some("mapped&value"));
    assert!(value.xml().attribute("MapTo").unwrap().expose_raw_value() == b"mapped&amp;value");
    assert_eq!(
        value.xml().parent().unwrap().index(),
        qual.children().next().unwrap().index()
    );
}

#[test]
fn unknown_types_structures_namespaces_and_validation_are_retained_without_support_claims() {
    let scoped = parse(&command(
        "<Parm Kwd='A' Type='CHAR'/><Future><Parm Kwd='A' Type='CHAR'/></Future>",
    ))
    .unwrap();
    assert_eq!(scoped.parameters().count(), 1);
    let text = command(
        "<Parm Kwd='VALUE' Type='FUTURE' CASE='MIXED' Prompt='info' Rel='EQ' RelVal='x'><Dep Future='rule'><DepParm Kwd='OTHER'/></Dep><x:Condition xmlns:x='urn:synthetic'>opaque&amp;text<Future a='secret'/></x:Condition></Parm>",
    );
    let definition = parse(&text).unwrap();
    let parameter = definition.parameters().next().unwrap();
    assert_eq!(parameter.value_type(), Some(ValueType::Unknown));
    assert!(parameter.has_uninterpreted_metadata());
    assert_eq!(
        parameter.attribute_role("CASE"),
        AttributeRole::Uninterpreted
    );
    let unknown_len = parse(&command("<Parm Kwd='A' Type='FUTURE' Len='variable'/>")).unwrap();
    let unknown_len = unknown_len.parameters().next().unwrap();
    assert_eq!(unknown_len.length(), None);
    assert_eq!(
        unknown_len.attribute_role("Len"),
        AttributeRole::Uninterpreted
    );
    assert!(unknown_len.xml().attribute("Len").unwrap().expose_value() == "variable");
    let zero = parse(&command("<Parm Kwd='A' Type='FUTURE' Len='0'/>")).unwrap();
    assert_eq!(
        zero.parameters().next().unwrap().length(),
        Some(Length {
            units: 0,
            scale: None
        })
    );
    assert_eq!(
        parameter.attribute_role("Rel"),
        AttributeRole::Uninterpreted
    );
    assert_eq!(
        parameter.attribute_role("Prompt"),
        AttributeRole::Informational
    );
    assert!(parameter.xml().attribute("RelVal").unwrap().expose_value() == "x");
    let children: Vec<_> = parameter.children().collect();
    assert_eq!(children.len(), 2);
    assert_eq!(children[0].kind(), ElementKind::Unknown);
    assert!(children[0].has_uninterpreted_metadata());
    assert!(children[1].xml().expose_name() == Some("x:Condition"));
    assert!(children[1].xml().expose_raw().starts_with(b"<x:Condition"));
    assert!(
        children[1]
            .children()
            .any(|n| n.kind() == ElementKind::Text && n.xml().expose_text() == Some("opaque"))
    );
    assert!(definition.document().nodes().any(|n| {
        n.attribute("a")
            .is_some_and(|a| a.expose_value() == "secret")
    }));
}

#[test]
fn optional_metadata_stays_absent_and_known_type_does_not_require_unobserved_lengths() {
    let definition = parse(&command("<Parm Kwd='A' Type='INT2'/><Parm Kwd='B' Type='INT4'/><Parm Kwd='C' Type='DATE'/><Parm Kwd='D' Type='PNAME' Len='5000'/><Parm Kwd='E' Type='QUAL'><Qual Type='NAME'/></Parm><Parm Kwd='F' Type='ELEM'><Elem Type='CHAR'/></Parm>")).unwrap();
    assert_eq!(definition.command().ccsid(), None);
    let types = [
        ValueType::Integer2,
        ValueType::Integer4,
        ValueType::Date,
        ValueType::PathName,
        ValueType::Qualified,
        ValueType::Elements,
    ];
    for (parameter, expected) in definition.parameters().zip(types) {
        assert_eq!(parameter.value_type(), Some(expected));
        assert_eq!(parameter.minimum(), None);
        assert_eq!(parameter.maximum(), None);
        assert_eq!(parameter.restricted(), None);
        if expected == ValueType::PathName {
            assert_eq!(
                parameter.length(),
                Some(Length {
                    units: 5000,
                    scale: None
                })
            );
        } else {
            assert_eq!(parameter.length(), None);
        }
    }
    for notation in ["3.1", "4.1", "5.3", "6.3", "7.4", "0.0", "1.4"] {
        let parsed = parse(&command(&format!(
            "<Parm Kwd='DECIMAL' Type='DEC' Len='{notation}'/>"
        )))
        .unwrap();
        assert!(
            parsed
                .parameters()
                .next()
                .unwrap()
                .length()
                .unwrap()
                .scale
                .is_some()
        );
    }
}

#[test]
fn required_attributes_duplicate_keywords_and_native_names_reject_without_normalization() {
    for text in [
        "<QcdCLCmd><Cmd CmdLib='TESTLIB'/></QcdCLCmd>",
        "<QcdCLCmd><Cmd CmdName='SAMPLE'/></QcdCLCmd>",
        "<QcdCLCmd><Cmd CmdName='sample' CmdLib='TESTLIB'/></QcdCLCmd>",
        "<QcdCLCmd><Cmd CmdName='SAMPLE' CmdLib='*LIBL'/></QcdCLCmd>",
        "<QcdCLCmd><Cmd CmdName='SAMPLE ' CmdLib='TESTLIB'/></QcdCLCmd>",
    ] {
        assert!(parse(text).is_err());
    }
    for body in [
        "<Parm Type='CHAR'/>",
        "<Parm Kwd='A'/>",
        "<Parm Kwd='A' Type=''/>",
        "<Parm Kwd='A' Type='QUAL'><Qual/></Parm>",
        "<Parm Kwd='A' Type='ELEM'><Elem/></Parm>",
        "<Parm Kwd='A' Type='CHAR'/><Parm Kwd='A' Type='INT4'/>",
        "<Parm Kwd='a' Type='CHAR'/>",
        "<Parm Kwd='1ABC' Type='CHAR'/>",
        "<Parm Kwd='ABCDEFGHIJK' Type='CHAR'/>",
    ] {
        assert!(parse(&command(body)).is_err());
    }
    assert!(parse("<QcdCLCmd><Cmd CmdName='@OK_1' CmdLib='$LIB'><Parm Kwd='#A_1' Type='CHAR'/></Cmd></QcdCLCmd>").is_ok());
}

#[test]
fn numeric_metadata_is_exact_checked_and_minimum_maximum_consistent() {
    for attr in [
        "Min='-1'",
        "Max='+1'",
        "Min='1.0'",
        "Max=' 1'",
        "Max='4294967296'",
        "Min=''",
        "Min='2' Max='1'",
        "Len='1..2'",
        "Len='.1'",
        "Len='1.'",
        "Rstd='yes'",
        "Rstd=''",
        "Len='1e3'",
    ] {
        assert_eq!(
            parse(&command(&format!("<Parm Kwd='A' Type='DEC' {attr}/>")))
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidDefinition
        );
    }
    for value in ["-1", "4294967296", "", "0x25"] {
        let text = format!(
            "<QcdCLCmd><Cmd CmdName='SAMPLE' CmdLib='TESTLIB' CCSID='{value}'/></QcdCLCmd>"
        );
        assert_eq!(
            parse(&text).unwrap_err().kind(),
            ErrorKind::InvalidDefinition
        );
    }
    let definition = parse("<QcdCLCmd><Cmd CmdName='SAMPLE' CmdLib='TESTLIB' CCSID='4294967295'><Parm Kwd='A' Type='CHAR' Min='0' Max='4294967295' Len='4294967295' Rstd='NO'/></Cmd></QcdCLCmd>").unwrap();
    assert_eq!(definition.command().ccsid(), Some(u32::MAX));
    assert_eq!(
        definition.parameters().next().unwrap().maximum(),
        Some(u32::MAX)
    );
    assert_eq!(
        definition.parameters().next().unwrap().restricted(),
        Some(false)
    );
}

#[test]
fn known_structure_requires_one_direct_command_and_value_attribute_but_keeps_empty_values() {
    for text in [
        "<Cmd CmdName='SAMPLE' CmdLib='TESTLIB'/>",
        "<QcdCLCmd/>",
        "<QcdCLCmd><Cmd CmdName='SAMPLE' CmdLib='TESTLIB'/><Cmd CmdName='OTHER' CmdLib='TESTLIB'/></QcdCLCmd>",
    ] {
        assert_eq!(
            parse(text).unwrap_err().kind(),
            ErrorKind::InvalidDefinition
        );
    }
    for children in [
        "<Qual Type='NAME'/>",
        "<Value Val='X'/>",
        "<Parm Kwd='A' Type='CHAR'><Parm Kwd='B' Type='CHAR'/></Parm>",
        "<Parm Kwd='A' Type='CHAR'><Values><Value MapTo='x'/></Values></Parm>",
        "not XML whitespace",
    ] {
        assert_eq!(
            parse(&command(children)).unwrap_err().kind(),
            ErrorKind::InvalidDefinition
        );
    }
    let definition = parse(&command(
        "<Parm Kwd='A' Type='CHAR'><SpcVal><Value Val='' MapTo=''/></SpcVal></Parm>",
    ))
    .unwrap();
    let value = definition
        .parameters()
        .next()
        .unwrap()
        .children()
        .next()
        .unwrap()
        .children()
        .next()
        .unwrap();
    assert!(value.expose_value() == Some(""));
    assert!(value.expose_mapping() == Some(""));
}

#[test]
fn typed_arena_cost_is_additional_exact_and_semantic_failure_precedes_allocation_charge() {
    let text = command("<Parm Kwd='A' Type='CHAR' Len='8'/>");
    let mut measure = Budget::new(ProgramLimits::default());
    let xml = document(&text, &mut measure).unwrap();
    let xml_cost = measure.used(Resource::TotalBytes);
    let definition = CommandDefinition::parse(xml, &mut measure).unwrap();
    let total = measure.used(Resource::TotalBytes);
    assert!(total > xml_cost);
    assert!(total < xml_cost * 2); // The raw/semantic document is not charged as a second owner.
    assert!(definition.node(usize::MAX).is_none());
    for (limit, success) in [(total - 1, false), (total, true)] {
        let limits = ProgramLimits::default()
            .with_limit(Resource::TotalBytes, limit)
            .unwrap();
        let mut budget = Budget::new(limits);
        let xml = document(&text, &mut budget).unwrap();
        let ptr = xml.expose_raw().as_ptr();
        let parsed = CommandDefinition::parse(xml, &mut budget);
        assert_eq!(parsed.is_ok(), success);
        if let Ok(parsed) = parsed {
            assert_eq!(parsed.document().expose_raw().as_ptr(), ptr);
            assert_eq!(budget.used(Resource::TotalBytes), total);
        } else {
            assert_eq!(
                budget.used(Resource::TotalBytes),
                xml_cost + std::mem::size_of::<usize>()
            );
        }
    }
    let invalid = command("<Parm Kwd='A' Type='CHAR' Min='2' Max='1'/>");
    let mut budget = Budget::new(ProgramLimits::default());
    let xml = document(&invalid, &mut budget).unwrap();
    let used = budget.used(Resource::TotalBytes);
    assert_eq!(
        CommandDefinition::parse(xml, &mut budget)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidDefinition
    );
    assert_eq!(budget.used(Resource::TotalBytes), used);
}

#[test]
fn nested_definition_retains_bounded_depth_and_count_from_shared_xml_admission() {
    let nested = format!(
        "<Parm Kwd='A' Type='ELEM'>{}<Elem Type='CHAR'/>{}</Parm>",
        "<Elem Type='ELEM'>".repeat(28),
        "</Elem>".repeat(28)
    );
    let text = command(&nested); // Root + Cmd + Parm + 29 Elem = depth 32.
    let definition = parse(&text).unwrap();
    assert_eq!(
        definition
            .document()
            .nodes()
            .filter(|n| n.expose_name() == Some("Elem"))
            .count(),
        29
    );
    let too_deep = command(&format!(
        "<Parm Kwd='A' Type='ELEM'>{}<Elem Type='CHAR'/>{}</Parm>",
        "<Elem Type='ELEM'>".repeat(29),
        "</Elem>".repeat(29)
    ));
    assert_eq!(parse(&too_deep).unwrap_err().kind(), ErrorKind::Limit);
    let shallow = command("<Parm Kwd='A' Type='CHAR'/><Parm Kwd='B' Type='CHAR'/>");
    for (resource, limit) in [
        (Resource::XmlNodes, 3),
        (Resource::XmlDepth, 2),
        (Resource::XmlAttributes, 1),
    ] {
        let mut budget = Budget::new(
            ProgramLimits::default()
                .with_limit(resource, limit)
                .unwrap(),
        );
        assert_eq!(
            document(&shallow, &mut budget).unwrap_err().kind(),
            ErrorKind::Limit
        );
    }
}

#[test]
fn implicit_formatting_of_definition_and_all_borrowed_views_hides_secret_content() {
    let canary = "SYNTHETIC_PRIVATE_PROMPT";
    let text = command(&format!(
        "<Parm Kwd='A' Type='CHAR' Prompt='{canary}'><Values><Value Val='{canary}'/></Values></Parm>"
    ));
    let definition = parse(&text).unwrap();
    let parameter = definition.parameters().next().unwrap();
    let output = format!(
        "{definition:?} {definition} {:?} {} {:?} {:?}",
        parameter,
        parameter,
        parameter.xml(),
        parameter.xml().attributes()
    );
    assert!(!output.contains(canary));
    assert!(!output.contains("SAMPLE"));
    assert!(!output.contains("TESTLIB"));
    let error = parse(&command(&format!("<Parm Kwd='{canary}' Type='CHAR'/>"))).unwrap_err();
    assert!(!format!("{error:?} {error}").contains(canary));
}
