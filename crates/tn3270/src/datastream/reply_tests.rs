use super::*;
use crate::{
    geometry::{Dimensions, Model},
    screen::{CellKind, ExtendedAttributes, FieldAttributes, Screen},
    telnet::WireBytes,
};

fn send(screen: &mut Screen, record: &[u8], extended: bool) -> WireBytes {
    let events = apply_host_record(screen, record, extended).unwrap();
    let [HostEvent::Send(bytes)] = <[_; 1]>::try_from(events).unwrap() else {
        panic!("expected one protocol reply");
    };
    bytes
}

fn replies(bytes: &[u8]) -> Vec<(u8, &[u8])> {
    assert_eq!(bytes[0], 0x88);
    let mut fields = Vec::new();
    let mut remaining = &bytes[1..];
    while !remaining.is_empty() {
        let length = usize::from(u16::from_be_bytes([remaining[0], remaining[1]]));
        let (field, rest) = remaining.split_at(length);
        assert_eq!(field[2], 0x81);
        fields.push((field[3], &field[4..]));
        remaining = rest;
    }
    fields
}

fn descriptor<'a>(fields: &[(u8, &'a [u8])], code: u8) -> &'a [u8] {
    fields.iter().find(|(id, _)| *id == code).unwrap().1
}

#[test]
fn query_capabilities_use_acs_order_and_describe_the_configured_model() {
    let mut screen = Screen::new(Model::Five, 37).unwrap();
    let reply = send(&mut screen, &[0x11, 0, 0, 1, 0xff, 2], true);
    let fields = replies(reply.expose());
    assert_eq!(
        fields.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [0x81, 0x84, 0x85, 0x86, 0x87, 0x88, 0xa6, 0x80],
    );
    assert_eq!(
        descriptor(&fields, 0x81),
        [
            1, 0, 0, 132, 0, 27, 0, 0, 1, 0, 96, 0, 1, 0, 96, 6, 12, 13, 236
        ],
    );
    assert_eq!(descriptor(&fields, 0x84), [0, 13, 236, 0]);
    assert_eq!(
        descriptor(&fields, 0xa6),
        [0, 0, 11, 1, 0, 0, 80, 0, 24, 0, 132, 0, 27],
    );
    assert_eq!(descriptor(&fields, 0x88), [0, 1, 2]);
    assert_eq!(
        descriptor(&fields, 0x80),
        [0x80, 0x81, 0x84, 0x85, 0x86, 0x87, 0x88, 0xa6]
    );
    assert!(screen.keyboard_locked());
    assert_eq!(screen.dimensions(), Dimensions::PRIMARY);
}

#[test]
fn query_list_deduplicates_and_returns_null_for_unsupported_only() {
    let mut screen = Screen::new(Model::Two, 37).unwrap();
    let listed = send(
        &mut screen,
        &[0xf3, 0, 0, 1, 0xff, 3, 0, 0x86, 0x80, 0x85, 0x80, 0xfd],
        true,
    );
    let fields = replies(listed.expose());
    assert_eq!(
        fields.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [0x85, 0x86, 0x80]
    );
    assert_eq!(
        descriptor(&fields, 0x80),
        [0x80, 0x81, 0x84, 0x85, 0x86, 0x87, 0x88, 0xa6]
    );

    let absent = send(&mut screen, &[0xf3, 0, 0, 1, 0xff, 3, 0, 0x95, 0xfd], true);
    assert_eq!(absent.expose(), [0x88, 0, 4, 0x81, 0xff]);
    let all = send(&mut screen, &[0xf3, 0, 0, 1, 0xff, 2], true);
    for mode in [0x40, 0x80] {
        let selected = send(&mut screen, &[0xf3, 0, 0, 1, 0xff, 3, mode, 0xfd], true);
        assert_eq!(selected, all);
    }
    let reduced = send(&mut screen, &[0xf3, 0, 0, 1, 0xff, 2], false);
    let fields = replies(reduced.expose());
    assert_eq!(
        fields.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [0x81, 0x84, 0x85, 0xa6, 0x80]
    );
    assert_eq!(descriptor(&fields, 0x80), [0x80, 0x81, 0x84, 0x85, 0xa6]);
}

#[test]
fn japanese_query_includes_the_measured_939_descriptors_and_ccsid_specific_ids() {
    let mut screen = Screen::new(Model::Two, 939).unwrap();
    let reply = send(&mut screen, &[0xf3, 0, 0, 1, 0xff, 2], true);
    let fields = replies(reply.expose());
    assert_eq!(
        descriptor(&fields, 0x85),
        [
            0x8e, 0, 10, 19, 0, 0, 0, 0, 11, 0, 0, 0, 0, 0, 0, 0, 4, 148, 4, 3, 0x80, 0x20, 0xf8,
            20, 19, 0x41, 0x7f, 1, 114, 1, 44, 1, 0, 0xf1, 0, 0, 0, 0, 3, 195, 1, 54,
        ]
    );
    assert_eq!(descriptor(&fields, 0x91), [0, 3, 1, 0x80, 3, 2, 1]);
    assert!(descriptor(&fields, 0x80).contains(&0x91));
    for (ccsid, sbcs, dbcs) in [
        (930, [4, 148, 1, 34], [1, 114, 1, 44]),
        (1399, [255, 255, 4, 3], [255, 255, 1, 44]),
    ] {
        let mut screen = Screen::new(Model::Two, ccsid).unwrap();
        let reply = send(&mut screen, &[0xf3, 0, 0, 1, 0xff, 2], true);
        let fields = replies(reply.expose());
        let chars = descriptor(&fields, 0x85);
        assert_eq!(&chars[16..20], &sbcs);
        assert_eq!(&chars[27..31], &dbcs);
    }
}

fn with_reference_fields(sa: bool) -> Screen {
    let mut screen = Screen::new(Model::Two, 37).unwrap();
    let mut input = vec![0xf5, 0xc2, 0x29, 3, 0xc0, 0xc1, 0x42, 0xf2, 0x41, 0xf4];
    if sa {
        input.extend([0x28, 0x42, 0xf2, 0x28, 0x41, 0xf4]);
    }
    input.extend([0xc1, 0, 0xc2, 8, 0xc5]);
    if sa {
        input.extend([0x28, 0, 0]);
    }
    input.extend([0x1d, 0xe1, 0xc3, 0x1d, 0xc0, 0xc4]);
    if !sa {
        input.push(0x13);
    }
    apply_host_record(&mut screen, &input, true).unwrap();
    screen
}

#[test]
fn read_modes_match_acs_field_buffer_and_modified_sequences() {
    let mut screen = with_reference_fields(false);
    let rb = send(&mut screen, &[0xf2], true);
    assert_eq!(rb.expose().len(), 1927);
    assert_eq!(
        &rb.expose()[..16],
        &[
            0x60, 0x40, 0xc9, 0x1d, 0xc1, 0xc1, 0, 0xc2, 8, 0xc5, 0x1d, 0x61, 0xc3, 0x1d, 0x40,
            0xc4
        ],
    );
    assert!(rb.expose()[16..].iter().all(|&byte| byte == 0));
    let rm = send(&mut screen, &[0xf6], true);
    assert_eq!(
        rm.expose(),
        [
            0x60, 0x40, 0xc9, 0x11, 0x40, 0xc1, 0xc1, 0xc2, 8, 0xc5, 0x11, 0x40, 0xc6, 0xc3
        ]
    );
    let rma = send(&mut screen, &[0x6e], true);
    assert_eq!(rma, rm);

    apply_host_record(&mut screen, &[0x11, 0, 5, 9, 0, 1], true).unwrap();
    let extended = send(&mut screen, &[0xf2], true);
    assert_eq!(extended.expose().len(), 1935);
    assert_eq!(
        &extended.expose()[..24],
        &[
            0x60, 0x40, 0xc9, 0x29, 3, 0xc0, 0xc1, 0x41, 0xf4, 0x42, 0xf2, 0xc1, 0, 0xc2, 8, 0xc5,
            0x29, 1, 0xc0, 0x61, 0xc3, 0x29, 0, 0xc4
        ],
    );
}

#[test]
fn character_mode_emits_selected_attribute_transitions_and_preserves_position() {
    let mut screen = with_reference_fields(true);
    apply_host_record(&mut screen, &[0x11, 0, 8, 9, 0, 2, 0x42, 0x41, 0x45], true).unwrap();
    let rb = send(&mut screen, &[0xf2], true);
    assert_eq!(rb.expose().len(), 1947);
    assert_eq!(
        &rb.expose()[..36],
        &[
            0x60, 0x40, 0x40, 0x29, 3, 0xc0, 0xc1, 0x41, 0xf4, 0x42, 0xf2, 0x28, 0x41, 0xf4, 0x28,
            0x42, 0xf2, 0xc1, 0, 0xc2, 8, 0xc5, 0x29, 1, 0xc0, 0x61, 0x28, 0x41, 0, 0x28, 0x42, 0,
            0xc3, 0x29, 0, 0xc4
        ]
    );
    let rm = send(&mut screen, &[0xf6], true);
    assert_eq!(
        rm.expose(),
        [
            0x60, 0x40, 0x40, 0x11, 0x40, 0xc1, 0x28, 0x41, 0xf4, 0x28, 0x42, 0xf2, 0xc1, 0xc2, 8,
            0xc5, 0x11, 0x40, 0xc6, 0x28, 0x41, 0, 0x28, 0x42, 0, 0xc3
        ]
    );
}

#[test]
fn pa_clear_and_pf_use_the_right_aid_and_short_form() {
    for (aid, code) in [
        (Aid::Pa1, 0x6c),
        (Aid::Pa2, 0x6e),
        (Aid::Pa3, 0x6b),
        (Aid::Clear, 0x6d),
    ] {
        let mut screen = with_reference_fields(false);
        assert_eq!(submit_aid(&mut screen, aid).unwrap().expose(), [code]);
        assert!(submit_aid(&mut screen, Aid::Enter).is_none());
        let rm = send(&mut screen, &[0x06], true);
        assert_eq!(rm.expose(), [code]);
        let rma = send(&mut screen, &[0x0e], true);
        let rb = send(&mut screen, &[0x02], true);
        let coordinates = if aid == Aid::Clear {
            [0x40, 0x40]
        } else {
            [0x40, 0xc9]
        };
        assert_eq!(&rma.expose()[..3], &[code, coordinates[0], coordinates[1]]);
        assert_eq!(&rb.expose()[..3], &rma.expose()[..3]);
        assert_eq!(rma.expose().len(), if aid == Aid::Clear { 3 } else { 14 });
        apply_host_record(&mut screen, &[0x6f], true).unwrap();
        assert_eq!(
            &send(&mut screen, &[0xf2], true).expose()[..3],
            &[0x60, 0x40, 0x40]
        );
    }
    let mut screen = Screen::new(Model::Two, 37).unwrap();
    assert!(submit_aid(&mut screen, Aid::Enter).is_none());
    let codes = [
        0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0x7a, 0x7b, 0x7c, 0xc1, 0xc2, 0xc3,
        0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0x4a, 0x4b, 0x4c,
    ];
    for (number, code) in (1..=24).zip(codes) {
        let key = FunctionKey::new(number).unwrap();
        assert_eq!(key.number(), number);
        apply_host_record(&mut screen, &[0xf1, 2], true).unwrap();
        assert_eq!(
            submit_aid(&mut screen, Aid::Pf(key)).unwrap().expose(),
            [code, 0x40, 0x40]
        );
    }
    assert_eq!(FunctionKey::new(0), None);
    assert_eq!(FunctionKey::new(25), None);
}

#[test]
fn raw_read_keeps_hidden_dbcs_and_graphics_off_the_snapshot_and_debug() {
    let mut screen = Screen::new(Model::Two, 939).unwrap();
    let styling = ExtendedAttributes {
        background: 0xf3,
        ..ExtendedAttributes::default()
    };
    let end = screen.dimensions().cells() - 1;
    screen.write_field(end, FieldAttributes::new(0x0d, styling));
    screen.write_field(7, FieldAttributes::default());
    for (i, byte) in [0x0e, 0x45, 0x62, 0x0f, 0, 0xc5, 0xc1]
        .into_iter()
        .enumerate()
    {
        screen.write_data(i as u16, byte, styling, i == 5);
    }
    assert!(
        screen.snapshot().cells[..7]
            .iter()
            .all(|cell| cell.kind == CellKind::Hidden)
    );
    let rm = send(&mut screen, &[0xf6], true);
    assert_eq!(
        rm.expose(),
        [
            0x60, 0x40, 0x40, 0x11, 0x40, 0x40, 0x0e, 0x45, 0x62, 0x0f, 8, 0xc5, 0xc1
        ]
    );
    assert_eq!(format!("{rm:?}"), "WireBytes { bytes: 13 }");
    let rb = send(&mut screen, &[0xf2], true);
    assert_eq!(
        &rb.expose()[3..12],
        &[0x0e, 0x45, 0x62, 0x0f, 0, 8, 0xc5, 0xc1, 0x1d]
    );
}

#[test]
fn read_partition_can_change_the_aid_and_buffers_at_the_exact_wire_position() {
    let mut screen = with_reference_fields(false);
    let record = [
        0xf3, 0, 5, 1, 0, 0xf2, 0, 5, 1, 0, 0xf6, 0, 7, 0x40, 0, 0xf5, 0xc2, 0xe7, 0, 5, 1, 0, 0xf2,
    ];
    let outputs = apply_host_record(&mut screen, &record, true).unwrap();
    let [
        HostEvent::Send(first),
        HostEvent::Send(modified),
        HostEvent::KeyboardRestored,
        HostEvent::Send(last),
    ] = outputs.as_slice()
    else {
        panic!("unexpected host event order");
    };
    assert_eq!(&first.expose()[..6], &[0x60, 0x40, 0xc9, 0x1d, 0xc1, 0xc1]);
    assert_eq!(
        &modified.expose()[..6],
        &[0x61, 0x40, 0xc9, 0x11, 0x40, 0xc1]
    );
    assert_eq!(&last.expose()[..4], &[0x60, 0x40, 0x40, 0xe7]);
}

#[test]
fn response_budget_rejects_full_record_instead_of_sending_a_prefix() {
    let mut screen = Screen::new(Model::Five, 37).unwrap();
    apply_host_record(&mut screen, &[0x7e, 0xc2, 0xc1], true).unwrap();
    let before = screen.snapshot();
    let mut requests = vec![0x11, 0, 5, 9, 0, 2];
    for _ in 0..6 {
        requests.extend([0, 5, 1, 0, 0xf2]);
    }
    assert_eq!(
        apply_host_record(&mut screen, &requests, true),
        Err(RecordError {
            kind: RecordErrorKind::WorkLimit,
            offset: requests.len()
        })
    );
    assert_eq!(screen.snapshot(), before);
    assert!(!screen.keyboard_locked());
    assert_eq!(*screen.reply_mode(), crate::screen::ReplyMode::Field);
}

#[test]
fn ordinary_read_modified_repeats_capabilities_until_a_write() {
    let mut screen = Screen::new(Model::Two, 37).unwrap();
    send(&mut screen, &[0x11, 0, 0, 1, 0xff, 2], true);
    let response = send(&mut screen, &[0xf6], true);
    let fields = replies(response.expose());
    assert_eq!(
        fields.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [0x81, 0xa6, 0x86, 0x87, 0x88, 0x85, 0x80]
    );
    assert_eq!(
        descriptor(&fields, 0x80),
        [0x80, 0x81, 0xa6, 0x86, 0x87, 0x88, 0x85]
    );
    assert_eq!(
        send(&mut screen, &[0x11, 0, 5, 1, 0, 0xf6], true).expose(),
        [0x61, 0x40, 0x40]
    );
    apply_host_record(&mut screen, &[0xf1, 2, 0xc1], true).unwrap();
    assert_eq!(
        send(&mut screen, &[0xf6], true).expose(),
        [0x60, 0x40, 0x40, 0xc1]
    );
}

#[test]
fn character_mode_preserves_requested_background_and_character_set_changes() {
    let mut screen = Screen::new(Model::Two, 37).unwrap();
    apply_host_record(
        &mut screen,
        &[
            0xf5, 0xc2, 0x29, 2, 0xc0, 0xc1, 0x45, 0xf3, 0x28, 0x45, 0xf6, 0x28, 0x43, 0xf1, 0xc5,
            0x28, 0, 0, 0xc1,
        ],
        true,
    )
    .unwrap();
    apply_host_record(&mut screen, &[0x11, 0, 7, 9, 0, 2, 0x43, 0x45], true).unwrap();
    let rb = send(&mut screen, &[0xf2], true);
    assert_eq!(rb.expose().len(), 1940);
    assert_eq!(
        &rb.expose()[..22],
        &[
            0x60, 0x40, 0x40, 0x29, 2, 0xc0, 0xc1, 0x45, 0xf3, 0x28, 0x45, 0xf6, 0x28, 0x43, 0xf1,
            0xc5, 0x28, 0x45, 0, 0x28, 0x43, 0,
        ]
    );
    assert_eq!(rb.expose()[22], 0xc1);
}

#[test]
fn repeated_reply_mode_attributes_leave_only_the_supported_membership_set() {
    let mut screen = with_reference_fields(true);
    let mut mode = vec![0x11, 0, 0, 9, 0, 2];
    mode.extend([0x42, 0x44, 0x41, 0x45, 0x43, 0x46].repeat(10_000));
    apply_host_record(&mut screen, &mode, true).unwrap();
    let crate::screen::ReplyMode::Character { attributes } = screen.reply_mode() else {
        panic!("character reply mode not applied");
    };
    assert_eq!(attributes.as_ref(), &[0x41, 0x42, 0x43, 0x45]);
    let duplicate_selection = send(&mut screen, &[0xf2], true);
    apply_host_record(
        &mut screen,
        &[0x11, 0, 9, 9, 0, 2, 0x41, 0x42, 0x43, 0x45],
        true,
    )
    .unwrap();
    assert_eq!(duplicate_selection, send(&mut screen, &[0xf2], true));
}
