use ts5250_hostserver::{
    program::{
        HostCapabilities, definition_retrieval,
        error::ErrorKind,
        limits::{Budget, ProgramLimits},
        names::{CommandName, Library, ObjectName, QualifiedObject},
        wire::{self, MessageOption},
    },
    secret::SecretBytes,
};

/// Different target and format encodings make accidental sharing visible without an encoder oracle.
#[test]
fn retrieval_target_uses_job_ccsid_but_format_literals_use_fixed_37() {
    for (library, expected) in [
        (Library::LibraryList, b"*LIBL     ".as_slice()),
        (Library::Current, b"*CURLIB   ".as_slice()),
    ] {
        let target = CommandName::new(QualifiedObject::new(
            library,
            ObjectName::new("SAMPLE").unwrap(),
        ));
        let caps = HostCapabilities {
            version: 0x70500,
            data_stream_level: 11,
            job_ccsid: 1208,
        };
        let mut budget = Budget::new(ProgramLimits::default());
        let (_, request) =
            definition_retrieval::prepare_size(target, caps, MessageOption::All, &mut budget)
                .unwrap()
                .into_parts();
        let (_, frame) = request.into_parts();
        let raw = frame.bind(1);
        let bytes = raw.expose();
        assert_eq!(&bytes[55..65], b"SAMPLE    ");
        assert_eq!(&bytes[65..75], expected);
        assert_eq!(
            &bytes[103..111],
            &[0xc4, 0xc5, 0xe2, 0xe3, 0xf0, 0xf1, 0xf0, 0xf0]
        );
        assert_eq!(
            &bytes[135..143],
            &[0xc3, 0xd4, 0xc4, 0xc4, 0xf0, 0xf1, 0xf0, 0xf0]
        );
    }
}

/// The public borrow helper must independently reject unknown usage, even outside a retrieval consumer.
#[test]
fn stored_prefix_never_exposes_unknown_output_as_interpreted_content() {
    let target = CommandName::new(QualifiedObject::new(
        Library::Current,
        ObjectName::new("SAMPLE").unwrap(),
    ));
    let caps = HostCapabilities {
        version: 0x70500,
        data_stream_level: 11,
        job_ccsid: 37,
    };
    let mut budget = Budget::new(ProgramLimits::default());
    let (_, request) =
        definition_retrieval::prepare_size(target, caps, MessageOption::All, &mut budget)
            .unwrap()
            .into_parts();
    let (plan, _) = request.into_parts();
    let raw = vec![
        0, 0, 0, 40, 0, 0, 0xe0, 8, 0, 0, 0, 0, 0, 0, 0, 1, 0, 4, 0x80, 3, 0, 0, 0, 1, 0, 0, 0, 16,
        0x11, 3, 0, 0, 0, 8, 0, 99, 1, 2, 3, 4,
    ];
    let reply = wire::decode_call(SecretBytes::new(raw), 1, &plan, &mut budget).unwrap();
    let output = reply.output(0).unwrap();
    assert_eq!(output.expose_body(), &[1, 2, 3, 4]);
    assert_eq!(
        output.expose_stored_prefix().unwrap_err().kind(),
        ErrorKind::Unsupported
    );
}
