use ts5250_hostserver::{
    program::{
        cl,
        definition::{CommandDefinition, CommandLibraryKind},
        error::ErrorKind,
        limits::{Budget, ProgramLimits},
        xml::Document,
    },
    secret::SecretBytes,
};

/// Native syntax is independently authored; only the observed selector spelling is shared with the host.
#[test]
fn current_library_metadata_is_retained_but_never_rewritten_into_executable_cl() {
    let mut budget = Budget::new(ProgramLimits::default());
    let raw =
        SecretBytes::new(b"<QcdCLCmd><Cmd CmdName='SAMPLE' CmdLib='*CURLIB'/></QcdCLCmd>".to_vec());
    let pointer = raw.expose().as_ptr();
    let document = Document::parse(raw, &mut budget).unwrap();
    let definition = CommandDefinition::parse(document, &mut budget).unwrap();
    assert_eq!(definition.library_kind(), CommandLibraryKind::Current);
    assert_eq!(definition.expose_command_library(), "*CURLIB");
    assert_eq!(definition.document().expose_raw().as_ptr(), pointer);
    assert_eq!(
        cl::build(&definition, &[], 37, &mut budget)
            .unwrap_err()
            .kind(),
        ErrorKind::Unsupported
    );
    for invalid in ["__CURLIB", "%CURLIB%", "*curlib", "*CURLIB "] {
        let raw = format!("<QcdCLCmd><Cmd CmdName='SAMPLE' CmdLib='{invalid}'/></QcdCLCmd>");
        let document = Document::parse(SecretBytes::new(raw.into_bytes()), &mut budget).unwrap();
        assert_eq!(
            CommandDefinition::parse(document, &mut budget)
                .unwrap_err()
                .kind(),
            ErrorKind::InvalidName
        );
    }
}
