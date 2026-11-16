//! Test-only allocator observation verifies bind ownership without exposing an allocation hook in the library.
use serde_json::Value;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};
use ts5250_hostserver::{
    limits::WireLimits,
    program::{
        HostCapabilities, Parameter,
        error::ErrorKind,
        limits::{Budget, ProgramLimits, Resource},
        names::{Library, ObjectName, ProgramName, QualifiedObject},
        wire::{
            MessageOption, Nlv, OutputArgument, ReplyKind, prepare_attributes, prepare_command,
            prepare_program,
        },
    },
    secret::SecretBytes,
    wire::Header,
};
thread_local! {static TRACK:Cell<(bool,usize)>=const{Cell::new((false,0))};}
struct Counting;
/// Observe only this thread so parallel tests cannot corrupt an allocation assertion.
fn allocated() {
    let _ = TRACK.try_with(|t| {
        let (active, n) = t.get();
        if active {
            t.set((true, n + 1));
        }
    });
}
// SAFETY: the observer delegates unchanged layouts/pointers/sizes to System and does not allocate itself.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        allocated();
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        allocated();
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        allocated();
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;
/// Independent synthetic byte notation never appears in assertion failure messages.
fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}
/// Use a separate call budget unless a test explicitly checks cumulative ownership.
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
/// Metadata independent of any live server is sufficient for pure request preparation.
fn caps(ds: u16) -> HostCapabilities {
    HostCapabilities {
        version: 0x70500,
        data_stream_level: ds,
        job_ccsid: 37,
    }
}
/// Translate only the fixture's closed message-option tag.
fn option(n: u64) -> MessageOption {
    match n {
        0 => MessageOption::All,
        1 => MessageOption::None,
        2 => MessageOption::Last,
        _ => panic!("synthetic option"),
    }
}
/// Construct a purpose-checked object without retaining a string in the prepared frame metadata.
fn name(library: Library) -> ProgramName {
    ProgramName::new(QualifiedObject::new(
        library,
        ObjectName::new("PGM").unwrap(),
    ))
}
/// The original independent fixture's explicit seven setup cases, confirmed by its producer owner.
fn parameter(case: u64) -> Parameter {
    match case {
        0 => Parameter::input(SecretBytes::new(vec![1, 2, 0, 0])),
        1 => Parameter::output(7).unwrap(),
        2 => Parameter::input_output(SecretBytes::new(vec![1, 2, 0, 0]), 7).unwrap(),
        3 => Parameter::Null,
        4 => Parameter::input(SecretBytes::new(vec![0; 1024])),
        5 => Parameter::input(SecretBytes::new(vec![0; 1025])),
        6 => Parameter::input_output(SecretBytes::new(vec![27, 27, 1, 2]), 1025).unwrap(),
        _ => panic!("synthetic parameter"),
    }
}

#[test]
fn source_attributes_and_45_typed_commands_match_complete_numeric_frames() {
    let f:Value=serde_json::from_str(include_str!("../../../.aidev/works/20261116-native-hostserver-program/01-pure-program/verification/t4-request-text-source.json")).unwrap();
    let (reply, frame) = prepare_attributes(Nlv::default(), &mut budget())
        .unwrap()
        .into_parts();
    assert_eq!(reply.kind(), ReplyKind::Attributes);
    assert!(frame.bind(0).expose() == hex(f["observations"]["attributes"].as_str().unwrap()));
    for (i, row) in f["observations"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let ds = row["ds"].as_u64().unwrap() as u16;
        let text = match row["case"].as_u64().unwrap() {
            0 => "",
            1 => "A1",
            2 if ds >= 10 => "A€\u{85}\u{FEFF}😀",
            2 => "A B",
            _ => unreachable!(),
        };
        let (reply, frame) = prepare_command(
            text.into(),
            caps(ds),
            option(row["option"].as_u64().unwrap()),
            &mut budget(),
        )
        .unwrap()
        .into_parts();
        assert_eq!(reply.kind(), ReplyKind::Command);
        let actual = frame.bind(0);
        assert!(
            actual.expose() == hex(row["wire"].as_str().unwrap()),
            "typed command row {i}"
        );
    }
}

#[test]
fn raw_constructor_15_command_options_and_lengths_stay_separate_from_typed_body() {
    let f: Value = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261116-native-hostserver-program/research/program-wire-facts.json"
    ))
    .unwrap();
    for row in f["observations"]["commands"].as_array().unwrap() {
        let ds = row["ds"].as_u64().unwrap() as u16;
        let (_, frame) = prepare_command(
            "ABC".into(),
            caps(ds),
            option(row["option"].as_u64().unwrap()),
            &mut budget(),
        )
        .unwrap()
        .into_parts();
        let actual = frame.bind(0);
        let b = actual.expose();
        assert_eq!(b[20] as u64, row["wire_option"].as_u64().unwrap());
        assert_eq!(
            u16::from_be_bytes(b[25..27].try_into().unwrap()) as u64,
            row["cp"].as_u64().unwrap()
        );
        let delta = if ds >= 10 { 3 } else { 0 };
        assert_eq!(b.len() as u64, row["length"].as_u64().unwrap() + delta);
        assert_eq!(
            u32::from_be_bytes(b[21..25].try_into().unwrap()) as u64,
            row["ll"].as_u64().unwrap() + delta
        );
    }
}

#[test]
fn source_168_program_records_preserve_usage_compression_and_explicit_null_policy() {
    let f: Value = serde_json::from_str(include_str!(
        "../../../.aidev/works/20261116-native-hostserver-program/research/program-wire-facts.json"
    ))
    .unwrap();
    let mut accepted = 0;
    let mut refused = 0;
    for (i, row) in f["observations"]["requests"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let ds = row["ds"].as_u64().unwrap() as u16;
        let case = row["case"].as_u64().unwrap();
        let prepared = prepare_program(
            name(Library::LibraryList),
            vec![parameter(case)],
            caps(ds),
            option(row["option"].as_u64().unwrap()),
            &mut budget(),
        );
        if case == 3 && ds < 6 {
            assert_eq!(
                prepared.unwrap_err().kind(),
                ErrorKind::UnsupportedCapability
            );
            refused += 1;
            continue;
        }
        let (reply, frame) = prepared.unwrap().into_parts();
        accepted += 1;
        assert_eq!(reply.kind(), ReplyKind::Program);
        assert_eq!(reply.parameter_count(), 1);
        let actual = frame.bind(0);
        let b = actual.expose();
        assert_eq!(
            b.len() as u64,
            row["length"].as_u64().unwrap(),
            "length row {i}"
        );
        assert_eq!(
            b[40] as u64,
            row["wire_option"].as_u64().unwrap(),
            "option row {i}"
        );
        assert_eq!(
            u32::from_be_bytes(b[43..47].try_into().unwrap()) as u64,
            row["ll"].as_u64().unwrap()
        );
        assert!(b[47..49] == [0x11, 0x03]);
        assert_eq!(
            u32::from_be_bytes(b[49..53].try_into().unwrap()) as u64,
            row["max"].as_u64().unwrap()
        );
        assert_eq!(
            u16::from_be_bytes(b[53..55].try_into().unwrap()) as u64,
            row["usage"].as_u64().unwrap(),
            "usage row {i}"
        );
        assert!(
            b[55..] == hex(row["data"].as_str().unwrap()),
            "body row {i}"
        );
    }
    assert_eq!((accepted, refused), (162, 6));
}

#[test]
fn independent_headers_library_selectors_and_nlv_have_exact_positions() {
    for (library, expected) in [
        (Library::LibraryList, vec![0x5C, 0xD3, 0xC9, 0xC2, 0xD3]),
        (
            Library::Current,
            vec![0x5C, 0xC3, 0xE4, 0xD9, 0xD3, 0xC9, 0xC2],
        ),
        (
            Library::Name(ObjectName::new("LIB").unwrap()),
            vec![0xD3, 0xC9, 0xC2],
        ),
    ] {
        let (reply, frame) = prepare_program(
            name(library),
            vec![],
            caps(12),
            MessageOption::Last,
            &mut budget(),
        )
        .unwrap()
        .into_parts();
        assert!(reply.outputs().is_empty());
        let actual = frame.bind(0x89ABCDEF);
        let b = actual.expose();
        let h = Header::decode_prefix(b, WireLimits::default()).unwrap();
        assert_eq!(h.total_length(), 43);
        assert_eq!(h.server_id(), 0xE008);
        assert_eq!(h.attributes(), 0);
        assert_eq!(h.instance(), 0);
        assert_eq!(h.correlation(), 0x89ABCDEF);
        assert_eq!(h.template_length(), 23);
        assert_eq!(h.request_id(), 0x1003);
        assert!(b[20..23] == [0xD7, 0xC7, 0xD4]);
        assert!(b[23..30].iter().all(|&v| v == 0x40));
        assert!(b[30..30 + expected.len()] == expected);
        assert!(b[30 + expected.len()..40].iter().all(|&v| v == 0x40));
        assert!(b[40..] == [6, 0, 0]);
    }
    let (_, frame) = prepare_attributes(Nlv::new(*b"0001").unwrap(), &mut budget())
        .unwrap()
        .into_parts();
    let actual = frame.bind(0);
    assert!(actual.expose()[24..28] == [0xF0, 0xF0, 0xF0, 0xF1]);
    assert!(actual.expose()[32..34] == [0, 0]);
    assert!(Nlv::new(*b"29A4").is_err());
}

#[test]
fn reply_mapping_retains_requested_capacity_instead_of_wire_maximum() {
    let p = vec![
        Parameter::input(SecretBytes::new(vec![1])),
        Parameter::input_output(SecretBytes::new(vec![1; 20]), 3).unwrap(),
        Parameter::output(7).unwrap(),
        Parameter::Null,
    ];
    let (reply, frame) = prepare_program(
        name(Library::Current),
        p,
        caps(6),
        MessageOption::None,
        &mut budget(),
    )
    .unwrap()
    .into_parts();
    assert_eq!(
        reply.outputs(),
        &[
            OutputArgument {
                index: 1,
                requested_capacity: 3
            },
            OutputArgument {
                index: 2,
                requested_capacity: 7
            }
        ]
    );
    assert_eq!(reply.parameter_count(), 4);
    let actual = frame.bind(1);
    let b = actual.expose();
    let second = 43 + 13;
    assert_eq!(
        u32::from_be_bytes(b[second + 6..second + 10].try_into().unwrap()),
        20
    );
    let (_, frame) = prepare_program(
        name(Library::Current),
        vec![Parameter::input(SecretBytes::new(vec![])), Parameter::Null],
        caps(6),
        MessageOption::None,
        &mut budget(),
    )
    .unwrap()
    .into_parts();
    let bound = frame.bind(0);
    assert!(bound.expose()[49..55] == [0, 0, 0, 0, 0, 11]);
    assert!(bound.expose()[61..67] == [0, 0, 0, 0, 0, 255]);
}

#[test]
fn validation_of_late_arguments_and_text_precedes_all_frame_storage_admission() {
    let mut b = budget();
    let p = vec![
        Parameter::input(SecretBytes::new(vec![1; 2000])),
        Parameter::Output { capacity: 0 },
    ];
    assert_eq!(
        prepare_program(
            name(Library::Current),
            p,
            caps(6),
            MessageOption::All,
            &mut b
        )
        .unwrap_err()
        .kind(),
        ErrorKind::InvalidParameter
    );
    assert_eq!(b.used(Resource::TotalBytes), 0);
    assert_eq!(b.used(Resource::Arguments), 0);
    let mut b = budget();
    assert_eq!(
        prepare_command("A😀".into(), caps(9), MessageOption::All, &mut b)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidText
    );
    assert_eq!(b.used(Resource::TotalBytes), 0);
    let mut bad = caps(12);
    bad.job_ccsid = 65535;
    assert_eq!(
        prepare_program(
            name(Library::Current),
            vec![],
            bad,
            MessageOption::None,
            &mut b
        )
        .unwrap_err()
        .kind(),
        ErrorKind::UnsupportedCcsid
    );
    assert_eq!(b.used(Resource::TotalBytes), 0);
    let p: Vec<_> = (0..36).map(|_| Parameter::Null).collect();
    let mut old = caps(6);
    old.version = 0x70000;
    assert!(prepare_program(name(Library::Current), p, old, MessageOption::All, &mut b).is_err());
    assert_eq!(b.used(Resource::TotalBytes), 0);
}

#[test]
fn command_utf16_unit_cap_and_encoding_boundaries_are_exact() {
    let l = ProgramLimits::default()
        .with_limit(Resource::CommandUnits, 4)
        .unwrap();
    let mut b = Budget::new(l);
    assert!(prepare_command("😀😀".into(), caps(10), MessageOption::All, &mut b).is_ok());
    let mut b = Budget::new(l);
    assert!(prepare_command("😀😀A".into(), caps(10), MessageOption::All, &mut b).is_err());
    assert_eq!(b.used(Resource::TotalBytes), 0);
    assert!(
        prepare_command(
            "A".repeat(32702),
            caps(10),
            MessageOption::None,
            &mut budget()
        )
        .is_ok()
    );
    assert!(
        prepare_command(
            "A".repeat(32703),
            caps(10),
            MessageOption::None,
            &mut budget()
        )
        .is_err()
    );
    let (_, frame) = prepare_command(
        "\u{FEFF}\u{85}\0".into(),
        caps(10),
        MessageOption::None,
        &mut budget(),
    )
    .unwrap()
    .into_parts();
    let actual = frame.bind(0);
    assert!(actual.expose()[31..] == [0xFE, 0xFF, 0, 0x85, 0, 0]);
    let mut japanese = caps(9);
    japanese.job_ccsid = 939;
    let (_, frame) = prepare_command("一".into(), japanese, MessageOption::None, &mut budget())
        .unwrap()
        .into_parts();
    assert!(frame.bind(0).expose()[27..] == [14, 0x45, 0x41, 15]);
}

#[test]
fn frame_and_metadata_costs_have_distinct_exact_limits_and_cumulative_ownership() {
    let l = ProgramLimits::default()
        .with_limit(Resource::FrameBytes, 34)
        .unwrap()
        .with_limit(Resource::TotalBytes, 34)
        .unwrap();
    let mut b = Budget::new(l);
    assert!(prepare_attributes(Nlv::default(), &mut b).is_ok());
    assert_eq!(b.used(Resource::TotalBytes), 34);
    assert!(prepare_attributes(Nlv::default(), &mut b).is_err());
    for resource in [Resource::FrameBytes, Resource::TotalBytes] {
        let mut b = Budget::new(ProgramLimits::default().with_limit(resource, 33).unwrap());
        assert!(prepare_attributes(Nlv::default(), &mut b).is_err());
        assert_eq!(b.used(Resource::TotalBytes), 0);
    }
    let cost = 55 + std::mem::size_of::<OutputArgument>();
    let l = ProgramLimits::default()
        .with_limit(Resource::TotalBytes, cost)
        .unwrap();
    let mut b = Budget::new(l);
    assert!(
        prepare_program(
            name(Library::Current),
            vec![Parameter::output(1).unwrap()],
            caps(12),
            MessageOption::All,
            &mut b
        )
        .is_ok()
    );
    assert_eq!(b.used(Resource::TotalBytes), cost);
    let mut b = Budget::new(l.with_limit(Resource::TotalBytes, cost - 1).unwrap());
    assert!(
        prepare_program(
            name(Library::Current),
            vec![Parameter::output(1).unwrap()],
            caps(12),
            MessageOption::All,
            &mut b
        )
        .is_err()
    );
    assert_eq!(b.used(Resource::TotalBytes), 0);
    let l = ProgramLimits::default()
        .with_limit(Resource::TotalBytes, 68)
        .unwrap();
    let mut b = Budget::new(l);
    b.charge(Resource::TotalBytes, 35).unwrap();
    assert!(prepare_attributes(Nlv::default(), &mut b).is_err());
    assert_eq!(b.used(Resource::TotalBytes), 35);
    let mut b = budget();
    b.charge(Resource::Arguments, 254).unwrap();
    assert!(
        prepare_program(
            name(Library::Current),
            vec![Parameter::Null, Parameter::Null],
            caps(12),
            MessageOption::All,
            &mut b
        )
        .is_err()
    );
    assert_eq!(b.used(Resource::Arguments), 254);
    assert_eq!(b.used(Resource::TotalBytes), 0);
}

#[test]
fn complete_frame_can_exceed_per_argument_eight_mib_without_a_full_body_copy() {
    let parameters = (0..2)
        .map(|_| {
            Parameter::input(SecretBytes::new(
                (0..4 << 20).map(|i| [1, 2, 3, 4][i % 4]).collect(),
            ))
        })
        .collect();
    let prepared = prepare_program(
        name(Library::Current),
        parameters,
        caps(12),
        MessageOption::None,
        &mut budget(),
    )
    .unwrap();
    assert_eq!(prepared.frame_len(), (8 << 20) + 67);
    let (_, frame) = prepared.into_parts();
    let b = frame.bind(0);
    assert_eq!(b.len(), (8 << 20) + 67);
}

#[test]
fn bind_and_metadata_handoff_allocate_nothing_and_format_no_secret() {
    let prepared = prepare_command(
        "SYNTHETIC_CANARY".into(),
        caps(10),
        MessageOption::None,
        &mut budget(),
    )
    .unwrap();
    let description = format!("{prepared:?} {prepared}");
    assert!(!description.contains("SYNTHETIC_CANARY"));
    TRACK.with(|t| t.set((false, 0)));
    TRACK.with(|t| t.set((true, 0)));
    let (reply, frame) = prepared.into_parts();
    let bound = frame.bind(0x12345678);
    let count = TRACK.with(|t| {
        let (_, n) = t.get();
        t.set((false, n));
        n
    });
    assert_eq!(count, 0);
    assert_eq!(reply.kind(), ReplyKind::Command);
    assert!(bound.expose()[12..16] == [0x12, 0x34, 0x56, 0x78]);
    assert_eq!(
        format!("{bound:?} {bound}"),
        "SecretBytes { redacted } SecretBytes { redacted }"
    );
}

#[test]
fn maximum_argument_count_and_late_invalid_preflight_do_not_allocate_a_frame() {
    let parameters = (0..255).map(|_| Parameter::Null).collect();
    let (plan, frame) = prepare_program(
        name(Library::Current),
        parameters,
        caps(12),
        MessageOption::None,
        &mut budget(),
    )
    .unwrap()
    .into_parts();
    assert_eq!(plan.parameter_count(), 255);
    let bound = frame.bind(0);
    assert!(bound.expose()[41..43] == [0, 255]);
    assert_eq!(bound.len(), 43 + 255 * 12);
    let parameters = (0..256).map(|_| Parameter::Null).collect();
    assert_eq!(
        prepare_program(
            name(Library::Current),
            parameters,
            caps(12),
            MessageOption::None,
            &mut budget()
        )
        .unwrap_err()
        .kind(),
        ErrorKind::Limit
    );
    let n = name(Library::Current);
    let parameters = vec![
        Parameter::input(SecretBytes::new(vec![1; 2000])),
        Parameter::Output { capacity: 0 },
    ];
    let mut b = budget();
    TRACK.with(|t| t.set((false, 0)));
    TRACK.with(|t| t.set((true, 0)));
    let result = prepare_program(n, parameters, caps(12), MessageOption::None, &mut b);
    let count = TRACK.with(|t| {
        let (_, n) = t.get();
        t.set((false, n));
        n
    });
    assert_eq!(count, 0);
    assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidParameter);
    assert_eq!(b.used(Resource::TotalBytes), 0);
    let prepared = prepare_program(
        name(Library::Current),
        vec![Parameter::output(3).unwrap(), Parameter::output(4).unwrap()],
        caps(12),
        MessageOption::None,
        &mut budget(),
    )
    .unwrap();
    TRACK.with(|t| t.set((true, 0)));
    let (plan, frame) = prepared.into_parts();
    let bound = frame.bind(42);
    let count = TRACK.with(|t| {
        let (_, n) = t.get();
        t.set((false, n));
        n
    });
    assert_eq!(count, 0);
    assert_eq!(plan.outputs().len(), 2);
    assert!(bound.expose()[12..16] == [0, 0, 0, 42]);
}
