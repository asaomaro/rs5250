use ts5250_hostserver::{
    program::{
        HostCapabilities, Parameter,
        definition_retrieval::{self, RetrievalError, SizePlan},
        limits::{Budget, ProgramLimits, Resource},
        names::{CommandName, Library, ObjectName, ProgramName, QualifiedObject},
        wire::{self, CallReply, MessageOption, ReplyPlan},
    },
    secret::SecretBytes,
};
/// Test targets are synthetic native names, never observed host identifiers.
fn target() -> CommandName {
    CommandName::new(QualifiedObject::new(
        Library::Name(ObjectName::new("TESTLIB").unwrap()),
        ObjectName::new("SAMPLE").unwrap(),
    ))
}
/// A supported synthetic command-server capability tuple.
fn capabilities() -> HostCapabilities {
    HostCapabilities {
        version: 0x70500,
        data_stream_level: 11,
        job_ccsid: 37,
    }
}
/// Retained assets are charged cumulatively within each test operation.
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
/// Preserve producer mappings while testing reply interpretation with independent literal envelopes.
fn size_stage(budget: &mut Budget) -> (SizePlan, ReplyPlan) {
    let (stage, request) =
        definition_retrieval::prepare_size(target(), capabilities(), MessageOption::All, budget)
            .unwrap()
            .into_parts();
    let (plan, _) = request.into_parts();
    (stage, plan)
}
/// Literal program terminal header and one ordinary output record, independent from the request encoder.
fn receiver(
    plan: &ReplyPlan,
    declared: u32,
    usage: u16,
    body: &[u8],
    rc: u16,
    budget: &mut Budget,
) -> CallReply {
    let mut bytes = vec![0; 24];
    bytes[6..8].copy_from_slice(&0xE008u16.to_be_bytes());
    bytes[12..16].copy_from_slice(&7u32.to_be_bytes());
    bytes[16..18].copy_from_slice(&4u16.to_be_bytes());
    bytes[18..20].copy_from_slice(&(if rc == 0 { 0x8003u16 } else { 0x9003u16 }).to_be_bytes());
    bytes[20..22].copy_from_slice(&rc.to_be_bytes());
    if rc == 0 {
        bytes[22..24].copy_from_slice(&1u16.to_be_bytes());
        bytes.extend_from_slice(&((12 + body.len()) as u32).to_be_bytes());
        bytes.extend_from_slice(&0x1103u16.to_be_bytes());
        bytes.extend_from_slice(&declared.to_be_bytes());
        bytes.extend_from_slice(&usage.to_be_bytes());
        bytes.extend_from_slice(body);
    }
    let n = bytes.len() as u32;
    bytes[..4].copy_from_slice(&n.to_be_bytes());
    wire::decode_call(SecretBytes::new(bytes), 7, plan, budget).unwrap()
}
/// Receiver headers carry returned and available as distinct raw fields.
fn header(returned: u32, available: u32) -> Vec<u8> {
    let mut out = returned.to_be_bytes().to_vec();
    out.extend_from_slice(&available.to_be_bytes());
    out
}

#[test]
fn initial_request_is_six_exact_parameters_with_fixed_formats_and_original_output_index() {
    let mut b = budget();
    let (stage, request) =
        definition_retrieval::prepare_size(target(), capabilities(), MessageOption::All, &mut b)
            .unwrap()
            .into_parts();
    let (plan, frame) = request.into_parts();
    assert_eq!(plan.parameter_count(), 6);
    assert_eq!(plan.outputs().len(), 1);
    assert_eq!(plan.outputs()[0].index, 3);
    assert_eq!(plan.outputs()[0].requested_capacity, 8);
    let raw = frame.bind(7);
    let bytes = raw.expose();
    assert_eq!(bytes.len(), 155);
    assert!(
        bytes[..20]
            == [
                0, 0, 0, 155, 0, 0, 0xE0, 8, 0, 0, 0, 0, 0, 0, 0, 7, 0, 23, 0x10, 3
            ]
    );
    assert!(bytes[20..30] == [0xD8, 0xC3, 0xC4, 0xD9, 0xC3, 0xD4, 0xC4, 0xC4, 0x40, 0x40]);
    assert!(bytes[30..40] == [0xD8, 0xE2, 0xE8, 0xE2, 0x40, 0x40, 0x40, 0x40, 0x40, 0x40]);
    assert!(bytes[40..43] == [5, 0, 6]);
    let expected: [(u32, u16, &[u8]); 6] = [
        (
            20,
            11,
            &[
                0xE2, 0xC1, 0xD4, 0xD7, 0xD3, 0xC5, 0x40, 0x40, 0x40, 0x40, 0xE3, 0xC5, 0xE2, 0xE3,
                0xD3, 0xC9, 0xC2, 0x40, 0x40, 0x40,
            ],
        ),
        (4, 11, &[0, 0, 0, 8]),
        (8, 11, &[0xC4, 0xC5, 0xE2, 0xE3, 0xF0, 0xF1, 0xF0, 0xF0]),
        (8, 22, &[]),
        (8, 11, &[0xC3, 0xD4, 0xC4, 0xC4, 0xF0, 0xF1, 0xF0, 0xF0]),
        (4, 11, &[]),
    ];
    let mut at = 43;
    for (declared, usage, body) in expected {
        let n = 12 + body.len();
        assert!(bytes[at..at + 4] == (n as u32).to_be_bytes());
        assert!(bytes[at + 4..at + 6] == [0x11, 3]);
        assert!(bytes[at + 6..at + 10] == declared.to_be_bytes());
        assert!(bytes[at + 10..at + 12] == usage.to_be_bytes());
        assert!(bytes[at + 12..at + n] == *body);
        at += n;
    }
    assert_eq!(at, bytes.len());
    assert!(!format!("{stage:?}").contains("SAMPLE"));
}

/// Complete two synthetic terminal replies without adding an XML parse or a third request.
fn complete(
    xml: &[u8],
    first_available: u32,
    full_available: u32,
) -> definition_retrieval::DefinitionReply {
    let mut b = budget();
    let (stage, plan) = size_stage(&mut b);
    let first = receiver(&plan, 8, 12, &header(0, first_available), 0, &mut b);
    let (first, next) = stage.decode(first, &mut b).into_parts();
    let full = next.unwrap().unwrap();
    let capacity = full.receiver_capacity();
    let (stage, request) = full.into_parts();
    let (plan, _) = request.into_parts();
    let mut body = header(xml.len() as u32, full_available);
    body.extend_from_slice(xml);
    let full = receiver(&plan, capacity as u32, 12, &body, 0, &mut b);
    let used = b.used(Resource::TotalBytes);
    let result = stage.decode(first, full);
    assert_eq!(b.used(Resource::TotalBytes), used);
    result
}

#[test]
fn full_request_uses_available_plus_eight_and_returned_is_only_the_xml_length() {
    let result = complete(b"<r/>", 12, 12);
    assert!(result.xml_result().unwrap() == Some("<r/>"));
    let output = result.full_reply().output(0).unwrap();
    assert_eq!(output.argument_index(), 3);
    assert_eq!(output.requested_capacity(), 20);
    assert_eq!(output.actual_len(), Some(20));
    assert_eq!(output.expose_stored_prefix().unwrap().len(), 12);
    assert_eq!(
        result.xml_result().unwrap().unwrap().as_ptr(),
        output
            .expose_stored_prefix()
            .unwrap()
            .as_ptr()
            .wrapping_add(8)
    );
    assert!(result.size_reply().expose_raw() != result.full_reply().expose_raw());
    // Fitting increases and decreases are not evidence of an atomic snapshot failure.
    assert!(complete(b"abcdefgh", 12, 16).xml_result().unwrap() == Some("abcdefgh"));
    assert!(complete(b"xy", 12, 10).xml_result().unwrap() == Some("xy"));
    // T4 preserves all returned UTF8 bytes; XML grammar and NUL rejection belong to Document.
    assert!(complete(b"x\0", 12, 10).xml_result().unwrap() == Some("x\0"));
}

/// A fitting receiver must not publish a prefix while the host claims more CDML is available.
#[test]
fn fitting_available_with_unreturned_cdml_is_a_typed_dimension_failure() {
    let result = complete(b"<r/>", 12, 16);
    assert_eq!(
        result.xml_result().unwrap_err(),
        RetrievalError::InvalidDimensions
    );
    assert!(!result.size_reply().expose_raw().is_empty());
    assert!(!result.full_reply().expose_raw().is_empty());
}

#[test]
fn compressed_output_borrows_existing_expansion_and_header_logical_zeros_need_no_materialization() {
    let mut b = budget();
    let (stage, plan) = size_stage(&mut b);
    let first = receiver(&plan, 8, 12, &header(0, 18), 0, &mut b);
    let (first, next) = stage.decode(first, &mut b).into_parts();
    let next = next.unwrap().unwrap();
    assert_eq!(next.receiver_capacity(), 26);
    let (stage, request) = next.into_parts();
    let (plan, _) = request.into_parts();
    let mut body = header(10, 18);
    body.extend_from_slice(&[27, b'a', b'a', 0, 5]);
    let full = receiver(&plan, 26, 22, &body, 0, &mut b);
    let output = full.output(0).unwrap();
    assert_eq!(output.actual_len(), Some(18));
    assert_eq!(output.expose_body().len(), 13);
    assert_eq!(output.expose_stored_prefix().unwrap().len(), 18);
    let prefix = output.expose_stored_prefix().unwrap().as_ptr();
    let used = b.used(Resource::TotalBytes);
    let result = stage.decode(first, full);
    assert!(result.xml_result().unwrap() == Some("aaaaaaaaaa"));
    assert_eq!(
        result.xml_result().unwrap().unwrap().as_ptr(),
        prefix.wrapping_add(8)
    );
    assert_eq!(b.used(Resource::TotalBytes), used);
    let (stage, plan) = size_stage(&mut b);
    let first = receiver(&plan, 8, 12, &[0, 0, 0, 0, 0, 0, 1], 0, &mut b);
    assert_eq!(
        stage
            .decode(first, &mut b)
            .next_result()
            .unwrap()
            .unwrap()
            .receiver_capacity(),
        264
    );
}

#[test]
fn invalid_empty_overflow_and_lowered_size_caps_retain_the_first_raw_reply() {
    for (returned, available, expected) in [
        (0, 0, RetrievalError::EmptyDefinition),
        (0, 8, RetrievalError::EmptyDefinition),
        (0, 7, RetrievalError::InvalidDimensions),
        (1, 12, RetrievalError::InvalidDimensions),
        (
            0,
            u32::MAX,
            RetrievalError::Program(ts5250_hostserver::program::error::ErrorKind::Overflow.into()),
        ),
    ] {
        let mut b = budget();
        let (stage, plan) = size_stage(&mut b);
        let first = receiver(&plan, 8, 12, &header(returned, available), 0, &mut b);
        let ptr = first.expose_raw().as_ptr();
        let result = stage.decode(first, &mut b);
        assert_eq!(result.next_result().unwrap_err(), expected);
        assert_eq!(result.reply().expose_raw().as_ptr(), ptr);
    }
    let mut b = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::XmlBytes, 4)
            .unwrap(),
    );
    let (stage, plan) = size_stage(&mut b);
    let first = receiver(&plan, 8, 12, &header(0, 13), 0, &mut b);
    let result = stage.decode(first, &mut b);
    assert!(
        matches!(result.next_result(),Err(RetrievalError::Program(e)) if e.kind()==ts5250_hostserver::program::error::ErrorKind::Limit)
    );
    let mut b = budget();
    let (stage, plan) = size_stage(&mut b);
    let first = receiver(&plan, 7, 12, &[0; 7], 0, &mut b);
    assert_eq!(
        stage.decode(first, &mut b).next_result().unwrap_err(),
        RetrievalError::InvalidDimensions
    );
}

#[test]
fn changed_means_proven_receiver_shortage_and_other_bad_dimensions_do_not_retry() {
    for (returned, available, expected) in [
        (0, 21, RetrievalError::ChangedDefinition),
        (0, 12, RetrievalError::EmptyDefinition),
        (13, 21, RetrievalError::ChangedDefinition),
        (5, 12, RetrievalError::InvalidDimensions),
        (
            u32::MAX,
            u32::MAX,
            RetrievalError::Program(ts5250_hostserver::program::error::ErrorKind::Overflow.into()),
        ),
    ] {
        let mut b = budget();
        let (stage, plan) = size_stage(&mut b);
        let first = receiver(&plan, 8, 12, &header(0, 12), 0, &mut b);
        let (first, next) = stage.decode(first, &mut b).into_parts();
        let (stage, request) = next.unwrap().unwrap().into_parts();
        let (plan, _) = request.into_parts();
        let full = receiver(&plan, 20, 12, &header(returned, available), 0, &mut b);
        let result = stage.decode(first, full);
        assert_eq!(result.xml_result().unwrap_err(), expected);
        assert!(!result.size_reply().expose_raw().is_empty());
        assert!(!result.full_reply().expose_raw().is_empty());
    }
    // Logical zero padding cannot be borrowed as fabricated document bytes.
    let mut b = budget();
    let (stage, plan) = size_stage(&mut b);
    let first = receiver(&plan, 8, 12, &header(0, 12), 0, &mut b);
    let (first, next) = stage.decode(first, &mut b).into_parts();
    let (stage, request) = next.unwrap().unwrap().into_parts();
    let (plan, _) = request.into_parts();
    let full = receiver(&plan, 20, 12, &header(4, 12), 0, &mut b);
    assert_eq!(
        stage.decode(first, full).xml_result().unwrap_err(),
        RetrievalError::InvalidDimensions
    );
    assert_eq!(
        complete(&[0xF0, 0x9F], 12, 10).xml_result().unwrap_err(),
        RetrievalError::InvalidUtf8
    );
}

#[test]
fn host_refusal_and_wrong_mapping_remain_separate_from_local_utf8_failure() {
    let mut b = budget();
    let (stage, plan) = size_stage(&mut b);
    let first = receiver(&plan, 8, 12, &[], 1024, &mut b);
    let result = stage.decode(first, &mut b);
    assert!(result.next_result().unwrap().is_none());
    assert_eq!(result.reply().return_code(), 1024);
    let (stage, plan) = size_stage(&mut b);
    let first = receiver(&plan, 8, 12, &header(0, 12), 0, &mut b);
    let (first, next) = stage.decode(first, &mut b).into_parts();
    let (stage, request) = next.unwrap().unwrap().into_parts();
    let (plan, _) = request.into_parts();
    let full = receiver(&plan, 20, 12, &[], 1024, &mut b);
    let result = stage.decode(first, full);
    assert!(result.xml_result().unwrap().is_none());
    assert_eq!(result.full_reply().return_code(), 1024);
    let wrong = ProgramName::new(QualifiedObject::new(
        Library::Current,
        ObjectName::new("PGM").unwrap(),
    ));
    let (wrong, _) = wire::prepare_program(
        wrong,
        vec![Parameter::output(8).unwrap()],
        capabilities(),
        MessageOption::All,
        &mut b,
    )
    .unwrap()
    .into_parts();
    let (stage, _) = size_stage(&mut b);
    let first = receiver(&wrong, 8, 12, &header(0, 12), 0, &mut b);
    assert_eq!(
        stage.decode(first, &mut b).next_result().unwrap_err(),
        RetrievalError::InvalidDimensions
    );
    let (stage, plan) = size_stage(&mut b);
    let first = receiver(&plan, 8, 99, &header(0, 12), 0, &mut b);
    assert_eq!(
        stage.decode(first, &mut b).next_result().unwrap_err(),
        RetrievalError::Unsupported
    );
}

#[test]
fn xml_cap_is_body_only_and_applies_to_both_the_hint_and_the_final_returned_region() {
    let cap = 1usize << 20;
    for (xml, success) in [(cap, true), (cap + 1, false)] {
        let mut b = budget();
        let (stage, plan) = size_stage(&mut b);
        let first = receiver(&plan, 8, 12, &header(0, (xml + 8) as u32), 0, &mut b);
        let result = stage.decode(first, &mut b);
        assert_eq!(result.next_result().is_ok(), success);
        if success {
            assert_eq!(
                result.next_result().unwrap().unwrap().receiver_capacity(),
                cap + 16
            );
        } else {
            assert!(
                matches!(result.next_result(),Err(RetrievalError::Program(e)) if e.kind()==ts5250_hostserver::program::error::ErrorKind::Limit)
            );
        }
    }
    let mut b = budget();
    let (stage, plan) = size_stage(&mut b);
    let first = receiver(&plan, 8, 12, &header(0, (cap + 8) as u32), 0, &mut b);
    let (first, next) = stage.decode(first, &mut b).into_parts();
    let (stage, request) = next.unwrap().unwrap().into_parts();
    let (plan, _) = request.into_parts();
    let full = receiver(
        &plan,
        (cap + 16) as u32,
        12,
        &header((cap + 1) as u32, (cap + 9) as u32),
        0,
        &mut b,
    );
    assert!(
        matches!(stage.decode(first,full).xml_result(),Err(RetrievalError::Program(e)) if e.kind()==ts5250_hostserver::program::error::ErrorKind::Limit)
    );
}

#[test]
fn request_preflight_and_secret_formatting_have_fixed_failures_without_xml_or_target_leaks() {
    let mut low = Budget::new(
        ProgramLimits::default()
            .with_limit(Resource::Arguments, 5)
            .unwrap(),
    );
    assert_eq!(
        definition_retrieval::prepare_size(target(), capabilities(), MessageOption::All, &mut low)
            .unwrap_err()
            .kind(),
        ts5250_hostserver::program::error::ErrorKind::Limit
    );
    assert_eq!(low.used(Resource::TotalBytes), 0);
    let mut b = budget();
    let (stage, plan) = size_stage(&mut b);
    let first = receiver(&plan, 8, 12, &header(0, 30), 0, &mut b);
    let result = stage.decode(first, &mut b);
    let output = format!(
        "{result:?} {result} {:?}",
        result.next_result().unwrap().unwrap()
    );
    assert!(!output.contains("SAMPLE"));
    assert!(!output.contains("TESTLIB"));
    let result = complete(b"SYNTHETIC_SECRET", 24, 24);
    let output = format!("{result:?} {result} {:?}", result.full_reply());
    assert!(!output.contains("SYNTHETIC_SECRET"));
    assert!(result.xml_result().unwrap() == Some("SYNTHETIC_SECRET"));
}
