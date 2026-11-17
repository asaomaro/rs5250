use ts5250_hostserver::{
    program::{
        error::ErrorKind,
        limits::{Budget, ProgramLimits, Resource},
        xml::{Document, NodeKind},
    },
    secret::SecretBytes,
};
/// All documents here are independent synthetic values, never vendor text or observed XML payloads.
fn owner(text: &str) -> SecretBytes {
    SecretBytes::new(text.as_bytes().to_vec())
}
/// A document's native retained assets receive a fresh parser budget by default.
fn parse(text: &str) -> Result<Document, ts5250_hostserver::program::error::ProgramError> {
    Document::parse(owner(text), &mut Budget::new(ProgramLimits::default()))
}

#[test]
fn raw_arena_parent_children_namespace_names_and_explicit_values_borrow_one_owner() {
    let raw = "<!--prolog--><p:Root xmlns:p='urn:example' a='&amp;'><Child empty=''/>&amp;&#x1F600;tail</p:Root><!--epilog-->";
    let document = parse(raw).unwrap();
    assert!(document.expose_raw() == raw.as_bytes());
    assert_eq!(document.node_count(), 5);
    assert_eq!(document.attribute_count(), 3);
    let root = document.root();
    assert_eq!(root.index(), 0);
    assert_eq!(root.kind(), NodeKind::Element);
    assert!(root.expose_name() == Some("p:Root"));
    assert!(root.parent().is_none());
    assert_eq!(root.children().count(), 4);
    assert!(root.attribute("xmlns:p").unwrap().expose_value() == "urn:example");
    assert!(root.attribute("a").unwrap().expose_raw_value() == b"&amp;");
    assert!(root.attribute("a").unwrap().expose_value() == "&");
    assert!(root.attribute("A").is_none());
    let child = root.children().next().unwrap();
    assert_eq!(child.kind(), NodeKind::Element);
    assert_eq!(child.parent().unwrap().index(), 0);
    assert!(child.expose_name() == Some("Child"));
    assert!(child.attribute("empty").unwrap().expose_value().is_empty());
    assert_eq!(child.children().count(), 0);
    assert!(child.expose_raw() == b"<Child empty=''/>");
    let text = root
        .children()
        .filter_map(|node| node.expose_text())
        .collect::<String>();
    assert!(text == "&😀tail");
    assert!(root.children().nth(1).unwrap().expose_raw() == b"&amp;");
    for node in document.nodes() {
        let range = node.raw_range();
        assert!(node.expose_raw() == &document.expose_raw()[range]);
    }
    assert!(document.node(5).is_none());
    let attr = root.attribute("a").unwrap();
    let value = attr.expose_raw_value();
    let start = document.expose_raw().as_ptr() as usize;
    let ptr = value.as_ptr() as usize;
    assert!(ptr >= start && ptr + value.len() <= start + document.expose_raw().len());
}

#[test]
fn utf8_bom_declaration_raw_offsets_and_semantic_text_remain_consistent() {
    for prefix in [
        "",
        "\u{FEFF}",
        "<?xml version='1.0' encoding='uTf-8' standalone='no'?>",
        "\u{FEFF}<?xml version='1.0'?>",
    ] {
        let raw = format!("{prefix}<r a='v'>\u{85}\u{FEFF}😀</r>");
        let document = parse(&raw).unwrap();
        assert!(document.expose_raw() == raw.as_bytes());
        assert!(document.root().expose_raw() == "<r a='v'>\u{85}\u{FEFF}😀</r>".as_bytes());
        assert!(
            document.root().children().next().unwrap().expose_text() == Some("\u{85}\u{FEFF}😀")
        );
    }
    assert!(parse("\u{FEFF}\u{FEFF}<r/>").is_err());
    assert!(parse(" <?xml version='1.0'?><r/>").is_err());
    assert!(parse("<!--x--><?xml version='1.0'?><r/>").is_err());
}

#[test]
fn forbidden_literal_and_referenced_controls_never_enter_native_values() {
    for number in 0..32 {
        let character = char::from_u32(number).unwrap();
        let raw = format!("<r>{character}</r>");
        let referenced = format!("<r a='&#{number};'/>");
        let allowed = matches!(number, 9 | 10 | 13);
        assert_eq!(parse(&raw).is_ok(), allowed, "literal control {number}");
        assert_eq!(
            parse(&referenced).is_ok(),
            allowed,
            "referenced control {number}"
        );
    }
    for character in ['\u{FFFE}', '\u{FFFF}'] {
        assert!(parse(&format!("<r>{character}</r>")).is_err());
    }
    for text in [
        "<r>&#0;</r>",
        "<r>&#xD800;</r>",
        "<r>&#x110000;</r>",
        "<r>&#xFFFE;</r>",
        "<r>&#999999999999999999999999;</r>",
    ] {
        assert!(parse(text).is_err());
    }
    let mut invalid = b"<r>".to_vec();
    invalid.extend_from_slice(&[0xED, 0xA0, 0x80]);
    invalid.extend_from_slice(b"</r>");
    assert_eq!(
        Document::parse(
            SecretBytes::new(invalid),
            &mut Budget::new(ProgramLimits::default())
        )
        .unwrap_err()
        .kind(),
        ErrorKind::InvalidXml
    );
}

#[test]
fn hostile_structure_duplicate_attributes_and_disallowed_constructs_have_fixed_errors() {
    let invalid = [
        "",
        " ",
        "<r>",
        "<r></x>",
        "</r>",
        "<r/><s/>",
        "text<r/>",
        "<r/>text",
        "&#32;<r/>",
        "<1r/>",
        "<r 1a='x'/>",
        "<r a='x' a='y'/>",
        "<r a='x'b='y'/>",
        "<r a=unquoted/>",
        "<r a='<bad'/>",
        "<r>]]></r>",
        "<r>&unknown;</r>",
        "<r>&amp</r>",
        "<r>&#;</r>",
        "<r>&#x;</r>",
        "<r>&#X20;</r>",
        "<r>&#-1;</r>",
        "<r><!--bad--comment--></r>",
        "<?xml version='1.0'encoding='UTF-8'?><r/>",
    ];
    for (i, text) in invalid.into_iter().enumerate() {
        let mut budget = Budget::new(ProgramLimits::default());
        assert!(
            Document::parse(owner(text), &mut budget).is_err(),
            "invalid structure {i}"
        );
        assert_eq!(budget.used(Resource::TotalBytes), 0);
    }
    for text in [
        "<!DOCTYPE r><r/>",
        "<!DOCTYPE r SYSTEM 'file:///synthetic'><r/>",
        "<!DOCTYPE r [<!ENTITY x 'value'>]><r>&x;</r>",
        "<?processing x?><r/>",
        "<r><![CDATA[value]]></r>",
        "<?xml version='1.1'?><r/>",
        "<?xml version='1.0' encoding='UTF-16'?><r/>",
    ] {
        assert_eq!(parse(text).unwrap_err().kind(), ErrorKind::UnsupportedXml);
    }
}

#[test]
fn xml_byte_node_and_root_based_depth_limits_are_exact_and_lower_only() {
    let text = "<r><a/><b/></r>";
    let bytes = text.len();
    let exact = ProgramLimits::default()
        .with_limit(Resource::XmlBytes, bytes)
        .unwrap()
        .with_limit(Resource::XmlNodes, 3)
        .unwrap()
        .with_limit(Resource::XmlDepth, 2)
        .unwrap();
    assert!(Document::parse(owner(text), &mut Budget::new(exact)).is_ok());
    for (resource, limit) in [
        (Resource::XmlBytes, bytes - 1),
        (Resource::XmlNodes, 2),
        (Resource::XmlDepth, 1),
    ] {
        let mut b = Budget::new(exact.with_limit(resource, limit).unwrap());
        assert_eq!(
            Document::parse(owner(text), &mut b).unwrap_err().kind(),
            ErrorKind::Limit
        );
        assert_eq!(b.used(Resource::TotalBytes), 0);
    }
    assert!(
        Document::parse(
            owner("<r/>"),
            &mut Budget::new(
                ProgramLimits::default()
                    .with_limit(Resource::XmlDepth, 1)
                    .unwrap()
            )
        )
        .is_ok()
    );
    assert!(
        Document::parse(
            owner("<r/>"),
            &mut Budget::new(
                ProgramLimits::default()
                    .with_limit(Resource::XmlNodes, 0)
                    .unwrap()
            )
        )
        .is_err()
    );
    let nested = format!("{}{}", "<r>".repeat(32), "</r>".repeat(32));
    assert!(parse(&nested).is_ok());
    let nested = format!("{}{}", "<r>".repeat(33), "</r>".repeat(33));
    assert_eq!(parse(&nested).unwrap_err().kind(), ErrorKind::Limit);
    let text = "<r>A&amp;B</r>";
    assert_eq!(parse(text).unwrap().node_count(), 4);
    assert!(
        Document::parse(
            owner(text),
            &mut Budget::new(
                ProgramLimits::default()
                    .with_limit(Resource::XmlNodes, 3)
                    .unwrap()
            )
        )
        .is_err()
    );
}

#[test]
fn attributes_are_limited_per_element_and_expansion_counts_utf8_bytes() {
    let attributes = (0..64).map(|i| format!(" a{i}=''")).collect::<String>();
    let raw = format!("<r><a{attributes}/><b{attributes}/></r>");
    let document = parse(&raw).unwrap();
    assert_eq!(document.attribute_count(), 128);
    assert_eq!(
        document
            .root()
            .children()
            .next()
            .unwrap()
            .attributes()
            .len(),
        64
    );
    let invalid = format!("<r{attributes} a64=''/>");
    assert_eq!(parse(&invalid).unwrap_err().kind(), ErrorKind::Limit);
    let no_attrs = ProgramLimits::default()
        .with_limit(Resource::XmlAttributes, 0)
        .unwrap();
    assert!(Document::parse(owner("<r/>"), &mut Budget::new(no_attrs)).is_ok());
    assert!(Document::parse(owner("<r a=''/ >"), &mut Budget::new(no_attrs)).is_err());
    assert!(Document::parse(owner("<r a=''/>"), &mut Budget::new(no_attrs)).is_err());
    let text = "<r a='&#x1F600;'>A&#13;</r>";
    assert_eq!(parse(text).unwrap().expanded_value_bytes(), 6);
    let exact = ProgramLimits::default()
        .with_limit(Resource::ExpandedValueBytes, 6)
        .unwrap();
    assert!(Document::parse(owner(text), &mut Budget::new(exact)).is_ok());
    assert_eq!(
        Document::parse(
            owner(text),
            &mut Budget::new(exact.with_limit(Resource::ExpandedValueBytes, 5).unwrap())
        )
        .unwrap_err()
        .kind(),
        ErrorKind::Limit
    );
    let empty = ProgramLimits::default()
        .with_limit(Resource::ExpandedValueBytes, 0)
        .unwrap();
    assert!(Document::parse(owner("<r a=''/>"), &mut Budget::new(empty)).is_ok());
    assert!(Document::parse(owner("<r> </r>"), &mut Budget::new(empty)).is_err());
}

#[test]
fn total_storage_admits_raw_metadata_and_semantic_owner_before_reserve() {
    let text = "<r a='&amp;'>A</r>";
    let mut measured = Budget::new(ProgramLimits::default());
    let document = Document::parse(owner(text), &mut measured).unwrap();
    let used = measured.used(Resource::TotalBytes);
    assert!(used > text.len() + document.expanded_value_bytes());
    let exact = ProgramLimits::default()
        .with_limit(Resource::TotalBytes, used)
        .unwrap();
    let mut b = Budget::new(exact);
    assert!(Document::parse(owner(text), &mut b).is_ok());
    assert_eq!(b.used(Resource::TotalBytes), used);
    let mut b = Budget::new(exact.with_limit(Resource::TotalBytes, used - 1).unwrap());
    assert_eq!(
        Document::parse(owner(text), &mut b).unwrap_err().kind(),
        ErrorKind::Limit
    );
    assert_eq!(b.used(Resource::TotalBytes), 0);
    let mut b = Budget::new(ProgramLimits::default());
    b.charge(Resource::TotalBytes, 7).unwrap();
    assert!(Document::parse(owner(text), &mut b).is_ok());
    assert_eq!(b.used(Resource::TotalBytes), used + 7);
    let mut b = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::TotalBytes, 0)
            .unwrap(),
    );
    assert!(Document::parse(owner("<r/>"), &mut b).is_err());
    assert_eq!(b.used(Resource::TotalBytes), 0);
}

#[test]
fn document_node_attribute_iterators_and_rejections_never_format_secret_content() {
    let text = "<SECRET_CANARY value='VALUE_CANARY'>TEXT_CANARY</SECRET_CANARY>";
    let document = parse(text).unwrap();
    let node = document.root();
    let attribute = node.attribute("value").unwrap();
    for rendered in [
        format!("{document:?} {document}"),
        format!("{node:?} {node}"),
        format!("{attribute:?} {attribute}"),
        format!("{:?}", document.nodes()),
        format!("{:?}", node.attributes()),
    ] {
        assert!(!rendered.contains("SECRET_CANARY"));
        assert!(!rendered.contains("VALUE_CANARY"));
        assert!(!rendered.contains("TEXT_CANARY"));
    }
    let error = parse("<SECRET_CANARY value='VALUE_CANARY' value='TEXT_CANARY'/>").unwrap_err();
    assert_eq!(error.to_string(), "invalid_xml");
    assert!(!format!("{error:?}").contains("CANARY"));
    assert!(std::error::Error::source(&error).is_none());
}

/// Moving a larger caller allocation retains its spare capacity even when the logical XML is short.
#[test]
fn owned_xml_spare_capacity_is_counted_without_changing_the_logical_xml_limit() {
    const XML: &[u8] = b"<root value='sample'/>";
    let mut measured = Budget::new(ProgramLimits::default());
    Document::parse(SecretBytes::new(XML.to_vec()), &mut measured).unwrap();
    let metadata = measured.used(Resource::TotalBytes) - XML.len();
    fn input(requested: usize) -> (SecretBytes, usize) {
        let mut raw = Vec::with_capacity(requested);
        raw.extend_from_slice(XML);
        let capacity = raw.capacity();
        (SecretBytes::new(raw), capacity)
    }
    for requested in [1024, 65536] {
        let (raw, capacity) = input(requested);
        let expected = metadata + capacity;
        let limits = ProgramLimits::default()
            .with_limit(Resource::XmlBytes, XML.len())
            .unwrap()
            .with_limit(Resource::TotalBytes, expected - 1)
            .unwrap();
        let mut rejected = Budget::new(limits);
        assert_eq!(
            Document::parse(raw, &mut rejected).unwrap_err().kind(),
            ErrorKind::Limit
        );
        assert_eq!(rejected.used(Resource::TotalBytes), 0);
        let (raw, capacity) = input(requested);
        let expected = metadata + capacity;
        let limits = ProgramLimits::default()
            .with_limit(Resource::XmlBytes, XML.len())
            .unwrap()
            .with_limit(Resource::TotalBytes, expected)
            .unwrap();
        let mut accepted = Budget::new(limits);
        let document = Document::parse(raw, &mut accepted).unwrap();
        assert_eq!(accepted.used(Resource::TotalBytes), expected);
        assert!(document.expose_raw() == XML);
    }
}

/// Lexical EMPTY is independent of semantic child count and of delimiters inside quoted attributes.
#[test]
fn lexical_content_distinguishes_empty_elements_from_ignored_or_semantic_children() {
    for (source, content) in [
        ("<R a='>'/>", false),
        ("<R a='>'></R>", false),
        ("<R><!--synthetic--></R>", true),
        ("<R> </R>", true),
        ("<R><C/></R>", true),
        ("<R>&#32;</R>", true),
        ("\u{FEFF}<R a='>'><!--synthetic--></R>", true),
    ] {
        let document = parse(source).unwrap();
        assert_eq!(document.root().has_lexical_content(), Some(content));
        for child in document
            .root()
            .children()
            .filter(|n| n.kind() == NodeKind::Text)
        {
            assert_eq!(child.has_lexical_content(), None);
        }
    }
    let document = parse("<R><!--synthetic--></R>").unwrap();
    assert!(document.root().children().next().is_none());
    assert_eq!(document.root().has_lexical_content(), Some(true));
}
