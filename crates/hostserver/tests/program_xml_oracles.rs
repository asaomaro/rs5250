//! Independent literal facts: child03 D5 (actual ACS attributes/JDK text) and XML1.0 syntax.
use ts5250_hostserver::{
    program::{
        limits::{Budget, ProgramLimits},
        xml::{Document, NodeKind},
    },
    secret::SecretBytes,
};

fn parse(source: &str) -> ts5250_hostserver::program::error::Result<Document> {
    Document::parse(
        SecretBytes::new(source.as_bytes().to_vec()),
        &mut Budget::new(ProgramLimits::default()),
    )
}

#[test]
fn xml_semantic_whitespace_matches_independent_source_literals_and_retains_original() {
    let source = "<root value='A\tB\r\nC\rD\nE&#9;F&#10;G&#13;H'>A\r\nB\rC\nD&#13;E</root>";
    let document = parse(source).unwrap();
    assert_eq!(document.expose_raw(), source.as_bytes());
    assert_eq!(
        document.root().attribute("value").unwrap().expose_value(),
        "A B C D E\tF\nG\rH"
    );
    let text: String = document
        .root()
        .children()
        .map(|node| {
            assert_eq!(node.kind(), NodeKind::Text);
            node.expose_text().unwrap()
        })
        .collect();
    assert_eq!(text, "A\nB\nC\nD\rE");
    assert_eq!(
        document
            .root()
            .attribute("value")
            .unwrap()
            .expose_raw_value(),
        b"A\tB\r\nC\rD\nE&#9;F&#10;G&#13;H"
    );
}

#[test]
fn decoded_predefined_entities_are_data_and_never_second_pass_markup() {
    let document = parse("<r x='&amp;lt;&amp;#13;'>&amp;lt;&amp;#13;</r>").unwrap();
    assert_eq!(
        document.root().attribute("x").unwrap().expose_value(),
        "&lt;&#13;"
    );
    let text: String = document
        .root()
        .children()
        .map(|node| node.expose_text().unwrap())
        .collect();
    assert_eq!(text, "&lt;&#13;");
    for source in ["<r x='&secret;'/>", "<r>&secret;</r>"] {
        assert!(parse(source).is_err());
    }
}

#[test]
fn attributes_and_declaration_require_xml_separators_and_order() {
    for source in [
        "<r a='x'b='y'/>",
        "<r a='x'\u{000b}b='y'/>",
        "<?xml version='1.0'encoding='UTF-8'?><r/>",
        "<?xml version='1.0' standalone='yes' encoding='UTF-8'?><r/>",
        "<?xml encoding='UTF-8' version='1.0'?><r/>",
        "<?xml version='1.0' version='1.0'?><r/>",
    ] {
        assert!(parse(source).is_err(), "malformed synthetic XML accepted");
    }
    for source in [
        "<r a = 'x'\t b=\"y\"/>",
        "<?xml version='1.0' encoding='utf-8' standalone='no'?><r/>",
        "\u{feff}<?xml version='1.0'?><r/>",
    ] {
        assert!(parse(source).is_ok(), "valid synthetic XML rejected");
    }
}

#[test]
fn comments_and_document_boundary_do_not_weaken_xml_well_formedness() {
    for source in [
        "<!--x---><r/>",
        "<!--x--y--><r/>",
        "<r>text]]>tail</r>",
        "<r/>\u{0085}",
        "<r/>\u{feff}",
        "<r/><r/>",
        "<r></ r>",
    ] {
        assert!(parse(source).is_err(), "malformed synthetic XML accepted");
    }
    let source = "<!--x-y--><r>\u{0085}&gt;</r><!--tail-->\r\n";
    let document = parse(source).unwrap();
    assert_eq!(document.expose_raw(), source.as_bytes());
    let text: String = document
        .root()
        .children()
        .map(|node| node.expose_text().unwrap())
        .collect();
    assert_eq!(text, "\u{0085}>");
}

#[test]
fn mixed_front_back_xml_traversal_keeps_parent_scope_and_never_repeats_nodes() {
    let document = parse("<r><a><deep/></a><b/><c>text</c></r>").unwrap();
    let mut children = document.root().children();
    assert_eq!(children.next().unwrap().expose_name(), Some("a"));
    assert_eq!(children.next_back().unwrap().expose_name(), Some("c"));
    assert_eq!(children.next_back().unwrap().expose_name(), Some("b"));
    assert!(children.next().is_none());
    assert!(children.next_back().is_none());
    let mut all = document.nodes();
    assert_eq!(all.next().unwrap().expose_name(), Some("r"));
    assert_eq!(all.next_back().unwrap().expose_text(), Some("text"));
    assert_eq!(all.next().unwrap().expose_name(), Some("a"));
    assert_eq!(all.next_back().unwrap().expose_name(), Some("c"));
    assert_eq!(all.next().unwrap().expose_name(), Some("deep"));
    assert_eq!(all.next_back().unwrap().expose_name(), Some("b"));
    assert!(all.next_back().is_none());
    assert!(all.next().is_none());
}
