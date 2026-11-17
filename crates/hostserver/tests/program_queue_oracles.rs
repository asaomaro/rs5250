use ts5250_hostserver::{
    program::{
        HostCapabilities, Parameter,
        error::ErrorKind,
        limits::{Budget, ProgramLimits, Resource},
        message_queue::{self, Action, KeySelection, Part, ReceiveOptions, Selector, Wait},
        names::{Library, ObjectName, ProgramName, QualifiedObject, QueueName},
        wire::{self, MessageOption, ReplyPlan},
    },
    secret::SecretBytes,
};

/// Synthetic capabilities keep target encoding independent from fixed API token encoding.
fn caps(ccsid: u32) -> HostCapabilities {
    HostCapabilities {
        version: 0x70500,
        data_stream_level: 11,
        job_ccsid: ccsid,
    }
}
fn budget() -> Budget {
    Budget::new(ProgramLimits::default())
}
fn queue() -> QueueName {
    QueueName::new(QualifiedObject::new(
        Library::Current,
        ObjectName::new("QUEUE").unwrap(),
    ))
}
/// Literal replies are independent of request emission and typed queue interpretation.
fn raw_reply(id: u16, rc: u16, outputs: &[(u32, u16, &[u8])]) -> SecretBytes {
    let mut bytes = vec![0; 24];
    bytes[6..8].copy_from_slice(&0xe008u16.to_be_bytes());
    bytes[12..16].copy_from_slice(&1u32.to_be_bytes());
    bytes[16..18].copy_from_slice(&4u16.to_be_bytes());
    bytes[18..20].copy_from_slice(&id.to_be_bytes());
    bytes[20..22].copy_from_slice(&rc.to_be_bytes());
    bytes[22..24].copy_from_slice(&(outputs.len() as u16).to_be_bytes());
    for &(declared, usage, body) in outputs {
        bytes.extend_from_slice(&((12 + body.len()) as u32).to_be_bytes());
        bytes.extend_from_slice(&0x1103u16.to_be_bytes());
        bytes.extend_from_slice(&declared.to_be_bytes());
        bytes.extend_from_slice(&usage.to_be_bytes());
        bytes.extend_from_slice(body);
    }
    let length = bytes.len() as u32;
    bytes[..4].copy_from_slice(&length.to_be_bytes());
    SecretBytes::new(bytes)
}
fn output_plan(capacity: usize, budget: &mut Budget) -> ReplyPlan {
    let name = ProgramName::new(QualifiedObject::new(
        Library::Current,
        ObjectName::new("PGM").unwrap(),
    ));
    wire::prepare_program(
        name,
        vec![Parameter::output(capacity).unwrap()],
        caps(37),
        MessageOption::All,
        budget,
    )
    .unwrap()
    .into_parts()
    .0
}

#[test]
fn logical_range_copy_preserves_offsets_rle_limits_and_untouched_destination_suffix() {
    let mut b = budget();
    let plan = output_plan(10, &mut b);
    let reply = wire::decode_call(
        raw_reply(0x8003, 0, &[(10, 12, &[1, 2, 3])]),
        1,
        &plan,
        &mut b,
    )
    .unwrap();
    let value = reply.output(0).unwrap();
    let mut out = [0xaa; 8];
    assert_eq!(value.copy_range_into(1..6, &mut out).unwrap(), 5);
    assert_eq!(out, [2, 3, 0, 0, 0, 0xaa, 0xaa, 0xaa]);
    out.fill(0xaa);
    assert_eq!(value.copy_range_into(7..10, &mut out).unwrap(), 3);
    assert_eq!(out, [0, 0, 0, 0xaa, 0xaa, 0xaa, 0xaa, 0xaa]);
    assert_eq!(value.copy_range_into(10..10, &mut []).unwrap(), 0);
    for range in [std::ops::Range { start: 6, end: 2 }, 0..11] {
        out.fill(0xaa);
        assert_eq!(
            value.copy_range_into(range, &mut out).unwrap_err().kind(),
            ErrorKind::InvalidWidth
        );
        assert_eq!(out, [0xaa; 8]);
    }
    let mut short = [0xaa; 4];
    assert_eq!(
        value.copy_range_into(1..6, &mut short).unwrap_err().kind(),
        ErrorKind::OutputTooSmall
    );
    assert_eq!(short, [0xaa; 4]);
    let plan = output_plan(16, &mut b);
    let reply = wire::decode_call(
        raw_reply(0x8003, 0, &[(16, 22, &[27, b'x', b'x', 0, 5])]),
        1,
        &plan,
        &mut b,
    )
    .unwrap();
    let value = reply.output(0).unwrap();
    let mut out = [0xaa; 6];
    assert_eq!(value.copy_range_into(3..7, &mut out).unwrap(), 4);
    assert_eq!(out, [b'x', b'x', b'x', b'x', 0xaa, 0xaa]);
    assert_eq!(
        value.copy_range_into(10..11, &mut out).unwrap_err().kind(),
        ErrorKind::InvalidWidth
    );
}

#[test]
fn queue_target_and_blank_key_do_not_change_fixed_format_and_selector_encoding() {
    let mut b = budget();
    let options = ReceiveOptions::new(
        176,
        Selector::First,
        KeySelection::Absent,
        Wait::NoWait,
        Action::Same,
    )
    .unwrap();
    let (plan, frame) = message_queue::prepare_receive(queue(), options, caps(1208), &mut b)
        .unwrap()
        .into_parts();
    assert_eq!(plan.program_reply_plan().outputs()[0].index, 0);
    assert_eq!(plan.program_reply_plan().outputs()[1].index, 8);
    let raw = frame.bind(1);
    let bytes = raw.expose();
    let mut records = Vec::new();
    let mut at = 43;
    while at < bytes.len() {
        let length = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        assert!(length >= 12);
        records.push(&bytes[at..at + length]);
        at += length;
    }
    assert_eq!(records.len(), 9);
    assert_eq!(
        &records[2][12..],
        &[0xd9, 0xc3, 0xe5, 0xd4, 0xf0, 0xf2, 0xf0, 0xf0]
    );
    assert_eq!(&records[3][12..], b"QUEUE     *CURLIB   ");
    assert_eq!(
        &records[4][12..],
        &[0x5c, 0xc6, 0xc9, 0xd9, 0xe2, 0xe3, 0x40, 0x40, 0x40, 0x40]
    );
    assert_eq!(&records[5][12..], &[0x40; 4]);
    assert_eq!(&records[8][6..10], &8u32.to_be_bytes());
    assert_eq!(&records[8][10..12], &33u16.to_be_bytes());
    assert!(records[8][12..].is_empty());
}

#[test]
fn logical_zero_message_materializes_only_returned_bytes_and_never_full_receiver_capacity() {
    let mut b = budget();
    let options = ReceiveOptions::new(
        4096,
        Selector::Any,
        KeySelection::Absent,
        Wait::NoWait,
        Action::Same,
    )
    .unwrap();
    let (plan, _) = message_queue::prepare_receive(queue(), options, caps(37), &mut b)
        .unwrap()
        .into_parts();
    let mut prefix = vec![0; 160];
    prefix[..4].copy_from_slice(&179u32.to_be_bytes());
    prefix[4..8].copy_from_slice(&179u32.to_be_bytes());
    prefix[152..156].copy_from_slice(&3u32.to_be_bytes());
    prefix[156..160].copy_from_slice(&3u32.to_be_bytes());
    let raw = wire::decode_call(
        raw_reply(0x8003, 0, &[(4096, 12, &prefix), (8, 13, &[])]),
        1,
        plan.program_reply_plan(),
        &mut b,
    )
    .unwrap();
    let before = b.used(Resource::TotalBytes);
    let result = plan.decode(raw, &mut b);
    let value = result.value_result().unwrap().unwrap();
    let message = value.message().unwrap();
    assert_eq!(message.returned_bytes(), 179);
    assert_eq!(message.expose_part(Part::Data), &[0, 0, 0]);
    assert!(!message.partial());
    assert_eq!(b.used(Resource::TotalBytes) - before, 179);
}
