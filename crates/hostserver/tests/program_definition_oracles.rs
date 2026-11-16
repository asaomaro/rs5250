//! Source facts are structural enums only; child03 D11 measured ACS and direct *LIBL twice.
use ts5250_hostserver::{
    program::{
        definition::{CommandDefinition, CommandLibraryKind},
        limits::{Budget, ProgramLimits},
        xml::Document,
    },
    secret::SecretBytes,
};

fn definition(library: &str) -> CommandDefinition {
    let source = format!("<QcdCLCmd><Cmd CmdName='TESTCMD' CmdLib='{library}'/></QcdCLCmd>");
    let mut budget = Budget::new(ProgramLimits::default());
    let xml = Document::parse(SecretBytes::new(source.into_bytes()), &mut budget).unwrap();
    CommandDefinition::parse(xml, &mut budget).unwrap()
}

#[test]
fn actual_cdml_library_list_spelling_is_retained_and_typed_as_a_selector() {
    let snapshot = definition("__LIBL");
    assert_eq!(snapshot.library_kind(), CommandLibraryKind::LibraryList);
    assert_eq!(snapshot.expose_command_library(), "__LIBL");
    assert_eq!(snapshot.expose_command_name(), "TESTCMD");
    assert!(snapshot.parameters().next().is_none());
    let literal = definition("TESTLIB");
    assert_eq!(literal.library_kind(), CommandLibraryKind::Literal);
    assert_eq!(literal.expose_command_library(), "TESTLIB");
    for invalid in ["__libl", "__LIBL ", "*LIBL", "badname", "A/B"] {
        let source = format!("<QcdCLCmd><Cmd CmdName='TESTCMD' CmdLib='{invalid}'/></QcdCLCmd>");
        let mut budget = Budget::new(ProgramLimits::default());
        let xml = Document::parse(SecretBytes::new(source.into_bytes()), &mut budget).unwrap();
        assert!(CommandDefinition::parse(xml, &mut budget).is_err());
    }
}

#[test]
fn familiar_names_inside_unknown_metadata_do_not_acquire_definition_authority() {
    let source = "<QcdCLCmd><Cmd CmdName='TESTCMD' CmdLib='TESTLIB'><Parm Kwd='VALUE' Type='CHAR'/><Future><Cmd Secret='CANARY'><Parm Kwd='VALUE'/><Value/></Cmd></Future></Cmd></QcdCLCmd>";
    let mut budget = Budget::new(ProgramLimits::default());
    let xml = Document::parse(SecretBytes::new(source.as_bytes().to_vec()), &mut budget).unwrap();
    let snapshot = CommandDefinition::parse(xml, &mut budget).unwrap();
    assert_eq!(snapshot.expose_command_name(), "TESTCMD");
    assert_eq!(snapshot.parameters().count(), 1);
    assert_eq!(snapshot.document().expose_raw(), source.as_bytes());
    let future = snapshot.command().children().nth(1).unwrap();
    let opaque = future.children().next().unwrap();
    assert_eq!(
        opaque.kind(),
        ts5250_hostserver::program::definition::ElementKind::Unknown
    );
    assert!(opaque.has_uninterpreted_metadata());
    assert_eq!(
        opaque.xml().attribute("Secret").unwrap().expose_value(),
        "CANARY"
    );
    assert_eq!(opaque.children().count(), 2);
}
