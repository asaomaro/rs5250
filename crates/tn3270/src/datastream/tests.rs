use crate::{
    geometry::{Dimensions, Model},
    screen::{CellKind, ExtendedAttributes, ReplyMode, Screen},
};

use super::*;

fn screen() -> Screen {
    Screen::new(Model::Five, 37).unwrap()
}

fn address(position: u16) -> [u8; 2] {
    Model::Five.alternate().encode_address(position).unwrap()
}

fn sba(bytes: &mut Vec<u8>, position: u16) {
    bytes.push(0x11);
    bytes.extend(address(position));
}

fn sf(id: u8, payload: &[u8]) -> Vec<u8> {
    let length = u16::try_from(3 + payload.len()).unwrap();
    let mut field = Vec::from(length.to_be_bytes());
    field.push(id);
    field.extend(payload);
    field
}

#[test]
fn sna_and_ebcdic_commands_select_the_same_sizes_and_requests() {
    let mut display = screen();
    for (ewa, ew) in [(0x0d, 0x05), (0x7e, 0xf5)] {
        apply_record(&mut display, &[ewa, 0x02, 0x11, 0x07, 0x80, 0xc1]).unwrap();
        assert_eq!(display.dimensions(), Model::Five.alternate());
        assert_eq!(display.snapshot().cells[1920].character, Some('A'));
        apply_record(&mut display, &[ew, 0x02, 0xc2]).unwrap();
        assert_eq!(display.dimensions(), Dimensions::PRIMARY);
        assert_eq!(display.snapshot().cells[0].character, Some('B'));
    }
    for (sna, ebcdic, kind) in [
        (0x02, 0xf2, ReadKind::Buffer),
        (0x06, 0xf6, ReadKind::Modified),
        (0x0e, 0x6e, ReadKind::ModifiedAll),
    ] {
        for command in [sna, ebcdic] {
            assert_eq!(
                apply_record(&mut display, &[command]).unwrap().effects,
                [Effect::Request(Request::Read {
                    kind,
                    from_partition: false
                })]
            );
        }
    }
}

#[test]
fn write_position_starts_at_the_cursor_and_then_moves_independently() {
    for command in [0x01, 0xf1] {
        let mut display = screen();
        let mut first = vec![0xf5, 0x02, 0xe2];
        sba(&mut first, 100);
        first.extend([0x13, 0xc1, 0xc2]);
        apply_record(&mut display, &first).unwrap();
        assert_eq!(display.write_address, 102);
        assert_eq!(display.cursor(), 100);

        apply_record(&mut display, &[command, 0x02, 0xd8]).unwrap();
        let cells = display.snapshot().cells;
        assert_eq!(cells[0].character, Some('S'));
        assert_eq!(cells[100].character, Some('Q'));
        assert_eq!(cells[101].character, Some('B'));
        assert_eq!(display.write_address, 101);
        assert_eq!(display.cursor(), 100);
    }
}

#[test]
fn field_orders_keep_their_attribute_cell_and_local_character_overrides() {
    let mut display = screen();
    let mut bytes = vec![
        0x05, 0x02, 0x28, 0x45, 0xf3, 0x29, 4, 0xc0, 0xe8, 0x42, 0xf2, 0x41, 0xf4, 0xfe, 1, 0xc1,
        0x28, 0, 0, 0xc2, 0x1d, 0xc0, 0xc3,
    ];
    sba(&mut bytes, 0);
    bytes.extend([0x2c, 2, 0xc0, 0xe9, 0x42, 0xf6, 0x13]);
    apply_record(&mut display, &bytes).unwrap();
    let first = display.field_at(1).unwrap();
    let cells = display.snapshot().cells;
    assert_eq!(first.position, 0);
    assert_eq!(first.length, 2);
    assert!(first.attributes.is_modified());
    assert_eq!(first.attributes.extended.foreground, 0xf6);
    assert_eq!(first.attributes.extended.highlight, 0xf4);
    assert_eq!(first.attributes.extended.input_control, 1);
    assert_eq!(display.cursor(), 1);
    assert_eq!(cells[0].kind, CellKind::Field);
    assert_eq!(cells[1].character, Some('A'));
    assert_eq!(cells[1].attributes.background, 0xf3);
    assert_eq!(cells[2].attributes.background, 0);
    assert_eq!(cells[3].kind, CellKind::Field);
    assert_eq!(cells[4].character, Some('C'));
}

#[test]
fn pt_nulls_a_field_tail_but_stops_at_the_end_without_wrapping_to_the_first() {
    let mut display = screen();
    let mut bytes = vec![0xf5, 0x02, 0x1d, 0xc0, 0xc1, 0xc2, 0xc3, 0xc4];
    sba(&mut bytes, 8);
    bytes.extend([0x1d, 0xe0, 0xe7, 0x1d, 0xc0, 0xe8]);
    sba(&mut bytes, 1);
    bytes.extend([0xd8, 0x05, 0xe9]);
    apply_record(&mut display, &bytes).unwrap();
    let cells = display.snapshot().cells;
    assert_eq!(cells[1].character, Some('Q'));
    assert!(cells[2..8].iter().all(|cell| cell.character.is_none()));
    assert_eq!(cells[9].character, Some('X'));
    assert_eq!(cells[11].character, Some('Z'));

    let mut next = vec![0xf1, 0, 0x11];
    next.extend(address(110));
    next.extend([0x05, 0xc5]);
    apply_record(&mut display, &next).unwrap();
    // ACS PT returns to physical zero upon passing the last field.
    assert_eq!(display.snapshot().cells[0].character, Some('E'));
}

#[test]
fn program_tab_on_unprotected_field_starts_that_field() {
    let mut display = screen();
    let mut record = vec![0xf5, 0x02];
    sba(&mut record, 5);
    record.extend([0x1d, 0xc0]);
    sba(&mut record, 5);
    record.extend([0x05, 0xc1]);
    apply_record(&mut display, &record).unwrap();
    assert_eq!(display.snapshot().cells[6].character, Some('A'));
    assert_eq!(display.snapshot().cells[5].kind, CellKind::Field);
}

#[test]
fn repeat_to_address_wraps_and_supports_graphic_and_dbcs_operands() {
    let mut display = Screen::new(Model::Two, 939).unwrap();
    let mut record = vec![0xf5, 0xc2];
    sba(&mut record, 1919);
    record.push(0x3c);
    record.extend(address(2));
    record.extend([0x08, 0xc5]);
    sba(&mut record, 79);
    record.extend([0x28, 0x43, 0xf8, 0x3c]);
    record.extend(address(83));
    record.extend([0x45, 0x62, 0x28, 0, 0, 0xc1]);
    apply_record(&mut display, &record).unwrap();
    let cells = display.snapshot().cells;
    for position in [1919, 0, 1] {
        assert_eq!(cells[position].kind, CellKind::Graphic);
        assert_eq!(cells[position].character, Some('┌'));
    }
    for position in [79, 81] {
        assert_eq!(cells[position].character, Some('日'));
        assert_eq!(cells[position + 1].kind, CellKind::DbcsTrail);
    }
    assert_eq!(cells[83].character, Some('A'));
    let mut repeat_all = vec![0xf1, 0, 0x3c];
    repeat_all.extend(address(0));
    repeat_all.push(0xc2);
    apply_record(&mut display, &repeat_all).unwrap();
    assert!(
        display
            .snapshot()
            .cells
            .iter()
            .all(|cell| cell.character == Some('B'))
    );
}

#[test]
fn repeat_operand_uses_the_destination_shift_and_keeps_the_next_order() {
    for (orders, observed) in [
        (
            &[0x0e, 0x3c, 0x40, 0xc6, 0x45, 0x62, 0x0f, 0xc1][..],
            &[0x0e, 0x45, 0x62, 0x45, 0x62, 0x0f, 0xc1][..],
        ),
        (
            &[0x0e, 0x3c, 0x40, 0xc6, 0, 0x1e, 0x0f, 0xc1],
            &[0x0e, 0, 0x1e, 0, 0x1e, 0x0f, 0xc1],
        ),
        (
            &[0x0e, 0x45, 0x62, 0x0f, 0x3c, 0x40, 0xc8, 0xc1, 0xc2],
            &[0x0e, 0x45, 0x62, 0x0f, 0xc1, 0xc1, 0xc1, 0xc2],
        ),
        (
            &[0x0e, 0x3c, 0x40, 0xc5, 0x45, 0x62],
            &[0x0e, 0x45, 0x62, 0x45, 0x62, 0],
        ),
        (
            &[0x0e, 0x3c, 0x40, 0xc5, 0x45, 0x62, 0x0f, 0xc1],
            &[0x0e, 0x45, 0x62, 0x45, 0x0f, 0xc1],
        ),
        (
            &[0x0e, 0x3c, 0x40, 0xc6, 0, 0x11, 0x40, 0xc8, 0x0f, 0xc1],
            &[0x0e, 0, 0, 0, 0, 0, 0, 0x0f, 0xc1],
        ),
        (
            &[0x0e, 0x45, 0x62, 0x1d, 0xc0, 0x3c, 0x40, 0xc8, 0xc1, 0xc2],
            &[0x0e, 0x45, 0x62, 0x1d, 0x40, 0xc1, 0xc1, 0xc1, 0xc2],
        ),
    ] {
        let mut display = Screen::new(Model::Two, 939).unwrap();
        let mut record = vec![0xf5, 0xc2, 0x1d, 0xc0];
        record.extend(orders);
        apply_record(&mut display, &record).unwrap();
        let events = apply_host_record(&mut display, &[0xf2], false).unwrap();
        let [HostEvent::Send(reply)] = events.as_slice() else {
            panic!("Read Buffer must return exactly one payload");
        };
        assert_eq!(&reply.expose()[5..][..observed.len()], observed);
    }
}

#[test]
fn repeat_lead_range_matches_the_active_code_page() {
    for (ccsid, expected) in [
        (930, [0xb3, 0xb3, 0xb3, 0xb3, 0x42]),
        (939, [0xb3, 0xb3, 0xb3, 0xb3, 0x42]),
        (1399, [0xb3, 0x42, 0xb3, 0x42, 0]),
    ] {
        for (prefix, stop, start) in [
            (&[0x1d, 0xc0, 0x0e][..], 0xc6, 6),
            (&[0x1d, 0xc0, 0x28, 0x43, 0xf8], 0xc5, 5),
            (&[0x29, 2, 0xc0, 0xc0, 0x43, 0xf8], 0xc5, 5),
        ] {
            let mut display = Screen::new(Model::Two, ccsid).unwrap();
            let mut record = vec![0xf5, 0xc2];
            record.extend(prefix);
            record.extend([0x3c, 0x40, stop, 0xb3, 0x42]);
            apply_record(&mut display, &record).unwrap();
            let events = apply_host_record(&mut display, &[0xf2], false).unwrap();
            let [HostEvent::Send(reply)] = events.as_slice() else {
                panic!("Read Buffer must return exactly one payload");
            };
            assert_eq!(&reply.expose()[start..][..expected.len()], &expected);
        }
    }
}

#[test]
fn erase_unprotected_orders_keep_protected_data_and_field_definitions() {
    for eau in [0x0f, 0x6f] {
        let mut display = screen();
        let mut record = vec![0xf5, 0x02, 0xc1, 0x1d, 0xe1, 0xe7];
        sba(&mut record, 1917);
        record.extend([0x1d, 0xc1, 0xc2, 0xc3]);
        apply_record(&mut display, &record).unwrap();
        let mut erase = vec![0xf1, 0x00];
        sba(&mut erase, 1919);
        erase.push(0x12);
        erase.extend(address(3));
        apply_record(&mut display, &erase).unwrap();
        let cells = display.snapshot().cells;
        for position in [0, 1919] {
            assert_eq!(cells[position].character, None);
        }
        assert_eq!(cells[1918].character, Some('B'));
        assert_eq!(cells[2].character, Some('X'));
        assert_eq!(display.write_address, 3);
        assert!(display.field_at(1918).unwrap().attributes.is_modified());

        display.aid = 0x7d;
        display.keyboard_locked = true;
        let result = apply_record(&mut display, &[eau]).unwrap();
        assert_eq!(result.effects, [Effect::KeyboardRestored]);
        assert!(!display.keyboard_locked());
        assert_eq!(display.aid, 0x60);
        assert_eq!(display.cursor(), 0);
        assert!(display.field_at(1918).unwrap().attributes.is_modified());
        assert!(display.field_at(2).unwrap().attributes.is_modified());
        assert_eq!(display.snapshot().cells[2].character, Some('X'));
        assert_eq!(display.snapshot().cells[1918].character, None);
    }
}

#[test]
fn wcc_restores_aid_and_reset_mdt_without_resetting_reply_mode_on_write() {
    let mut display = screen();
    display.reply_mode = ReplyMode::ExtendedField;
    display.aid = 0x7d;
    apply_record(&mut display, &[0xf5, 0x02, 0x1d, 0xc1]).unwrap();
    assert!(display.field_at(0).unwrap().attributes.is_modified());
    let result = apply_record(&mut display, &[0xf1, 0x47]).unwrap();
    assert_eq!(result.effects, [Effect::Alarm, Effect::KeyboardRestored]);
    assert!(!display.field_at(0).unwrap().attributes.is_modified());
    assert_eq!(display.aid, 0x60);
    assert_eq!(*display.reply_mode(), ReplyMode::ExtendedField);
    apply_record(&mut display, &[0x0d, 0x40]).unwrap();
    assert_eq!(*display.reply_mode(), ReplyMode::Field);
}

#[test]
fn query_length_zero_and_partition_reads_are_typed_and_ordered() {
    let mut display = screen();
    let first = apply_record(&mut display, &[0x11, 0, 0, 1, 0xff, 2]).unwrap();
    assert_eq!(
        first.effects,
        [Effect::Request(Request::Query(QueryRequest::All))]
    );
    assert!(display.keyboard_locked());
    let mut record = vec![0xf3];
    record.extend(sf(1, &[0xff, 3, 0x40, 0xa6, 0x85]));
    record.extend(sf(1, &[0, 0xf2]));
    record.extend(sf(1, &[0, 0xf6]));
    record.extend(sf(1, &[0, 0x6e]));
    let result = apply_record(&mut display, &record).unwrap();
    assert_eq!(
        result.effects,
        [
            Effect::Request(Request::Query(QueryRequest::List {
                selection: QuerySelection::EquivalentAndListed,
                codes: Box::from([0xa6, 0x85]),
            })),
            Effect::Request(Request::Read {
                kind: ReadKind::Buffer,
                from_partition: true
            }),
            Effect::Request(Request::Read {
                kind: ReadKind::Modified,
                from_partition: true
            }),
            Effect::Request(Request::Read {
                kind: ReadKind::ModifiedAll,
                from_partition: true
            }),
        ]
    );
}

#[test]
fn wsf_applies_nested_writes_reply_mode_and_erase_reset_in_wire_order() {
    let mut display = screen();
    apply_record(&mut display, &[0x7e, 0xc2]).unwrap();
    display.reply_mode = ReplyMode::ExtendedField;
    let mut nested = vec![0x11];
    nested.extend(sf(0x99, &[0x00, 0xf5, 0x02]));
    nested.extend(sf(0x40, &[0, 0xf5, 0xc3, 0x1d, 0xc0, 0xc1]));
    nested.extend(sf(0x09, &[0, 2, 0x42, 0xbe, 0x45]));
    assert_eq!(
        apply_record(&mut display, &nested).unwrap().effects,
        [Effect::KeyboardRestored]
    );
    assert_eq!(display.snapshot().cells[1].character, Some('A'));
    assert_eq!(display.dimensions(), Model::Five.alternate());
    assert_eq!(
        *display.reply_mode(),
        ReplyMode::Character {
            attributes: Box::from([0x42, 0x45])
        }
    );

    let mut another_write = vec![0x11];
    another_write.extend(sf(0x40, &[0, 0xf5, 0x40]));
    apply_record(&mut display, &another_write).unwrap();
    assert!(matches!(display.reply_mode(), ReplyMode::Character { .. }));

    let mut reset = vec![0x11];
    reset.extend(sf(3, &[0x80]));
    apply_record(&mut display, &reset).unwrap();
    assert_eq!(*display.reply_mode(), ReplyMode::Field);
    assert_eq!(display.dimensions(), Model::Five.alternate());
    assert!(display.field_at(1).is_none());
    assert_eq!(display.snapshot().cells[1].character, None);
}

#[test]
fn failures_do_not_publish_partial_screen_state_or_restore_keyboard() {
    let mut display = screen();
    let attributes = ExtendedAttributes::default();
    assert!(display.write_data(0, 0xc1, attributes, false));
    display.aid = 0x7d;
    display.reply_mode = ReplyMode::ExtendedField;
    let before = display.snapshot();
    let cases: &[(&[u8], RecordErrorKind, usize)] = &[
        (&[], RecordErrorKind::Truncated, 0),
        (&[0x7c], RecordErrorKind::UnsupportedCommand, 0),
        (&[0xf5], RecordErrorKind::Truncated, 1),
        (
            &[0xf1, 0x07, 0xc2, 0x11, 0x07, 0x80],
            RecordErrorKind::InvalidAddress,
            4,
        ),
        (&[0xf1, 0x07, 0xc2, 0x1d], RecordErrorKind::Truncated, 4),
        (
            &[0xf1, 0x07, 0xc2, 0x29, 0x02, 0xc0, 0x00],
            RecordErrorKind::Truncated,
            5,
        ),
        (
            &[0xf1, 0x07, 0xc2, 0x28, 0x42],
            RecordErrorKind::Truncated,
            5,
        ),
        (
            &[0xf1, 0x07, 0xc2, 0x2c, 1, 0xc0],
            RecordErrorKind::Truncated,
            5,
        ),
        (&[0xf1, 0x07, 0xc2, 0x08], RecordErrorKind::Truncated, 4),
        (
            &[0xf1, 0x07, 0xc2, 0x3c, 0xc1, 0xc1, 0x08],
            RecordErrorKind::Truncated,
            7,
        ),
        (&[0xf2, 0x41], RecordErrorKind::InvalidStructure, 1),
        (&[0xf3, 0, 2], RecordErrorKind::InvalidStructure, 1),
        (&[0xf3, 0, 0], RecordErrorKind::Truncated, 3),
        (&[0xf3, 0, 8, 1, 0xff, 2], RecordErrorKind::Truncated, 3),
    ];
    for (record, kind, offset) in cases {
        assert_eq!(
            apply_record(&mut display, record),
            Err(RecordError {
                kind: *kind,
                offset: *offset
            })
        );
        assert_eq!(display.snapshot(), before);
        assert!(display.keyboard_locked());
        assert_eq!(display.aid, 0x7d);
        assert_eq!(display.write_address, 0);
        assert_eq!(*display.reply_mode(), ReplyMode::ExtendedField);
    }
}

#[test]
fn a_later_invalid_structured_field_prevents_prior_query_and_writes() {
    let mut record = vec![0x11];
    record.extend(sf(1, &[0xff, 2]));
    record.extend(sf(9, &[0, 1]));
    record.extend(sf(0x40, &[0, 0x0d, 0xc7, 0xc2, 0x13]));
    record.extend(sf(9, &[0]));
    let mut display = screen();
    assert!(display.write_data(0, 0xc1, ExtendedAttributes::default(), false));
    let before = display.snapshot();
    assert!(matches!(
        apply_record(&mut display, &record),
        Err(RecordError {
            kind: RecordErrorKind::Truncated,
            ..
        })
    ));
    assert_eq!(display.snapshot(), before);
    assert_eq!(*display.reply_mode(), ReplyMode::Field);
    assert!(display.keyboard_locked());
}

#[test]
fn reads_use_the_screen_and_reply_mode_at_their_wire_position() {
    let mut display = screen();
    apply_record(&mut display, &[0xf5, 0x02, 0xc1]).unwrap();
    let mut record = vec![0xf3];
    record.extend(sf(1, &[0, 0xf2]));
    record.extend(sf(0x40, &[0, 0xf1, 0, 0xc2]));
    record.extend(sf(9, &[0, 1]));
    record.extend(sf(1, &[0, 0xf2]));
    record.extend(sf(0x40, &[0, 0xf1, 0, 0xc3]));
    let capture = |screen: &Screen, effect| {
        assert!(matches!(effect, Effect::Request(_)));
        Ok((
            screen.snapshot().cells[0].character,
            screen.reply_mode().clone(),
        ))
    };
    let reads = inbound::apply_with(&mut display, &record, capture).unwrap();
    assert_eq!(
        reads,
        [
            (Some('A'), ReplyMode::Field),
            (Some('B'), ReplyMode::ExtendedField)
        ]
    );
    assert_eq!(display.snapshot().cells[0].character, Some('C'));
    record.extend([0x00, 0x02]);
    assert!(inbound::apply_with(&mut display, &record, capture).is_err());
    assert_eq!(display.snapshot().cells[0].character, Some('C'));
}

#[test]
fn an_so_byte_never_consumes_a_later_order_or_hides_a_missing_operand() {
    let mut display = Screen::new(Model::Two, 939).unwrap();
    apply_record(&mut display, &[0xf5, 2, 0xc1]).unwrap();
    let before = display.snapshot();
    let malformed = [0xf1, 0, 0xc2, 0x0e, 0x11, 0x40];
    assert_eq!(
        apply_record(&mut display, &malformed),
        Err(RecordError {
            kind: RecordErrorKind::Truncated,
            offset: 5
        })
    );
    assert_eq!(display.snapshot(), before);
    let mut valid = malformed.to_vec();
    valid.push(0x50);
    valid.extend([0x0f, 0xc2]);
    apply_record(&mut display, &valid).unwrap();
    let cells = display.snapshot().cells;
    assert_eq!(cells[1].kind, CellKind::ShiftOut);
    assert_eq!(cells[16].kind, CellKind::ShiftIn);
    assert_eq!(cells[17].character, Some('B'));
}

#[test]
fn input_field_count_and_expanded_work_limits_are_atomic() {
    let mut display = screen();
    apply_record(&mut display, &[0x7e, 0x02, 0xc1]).unwrap();
    let before = display.snapshot();
    let mut wsf = vec![0xf3];
    let ignored = sf(0x99, &[]);
    for _ in 0..MAX_STRUCTURED_FIELDS {
        wsf.extend(&ignored);
    }
    assert!(apply_record(&mut display, &wsf).is_ok());
    let last = wsf.len();
    wsf.extend(ignored);
    assert_eq!(
        apply_record(&mut display, &wsf),
        Err(RecordError {
            kind: RecordErrorKind::WorkLimit,
            offset: last
        })
    );
    assert_eq!(display.snapshot(), before);

    let mut record = vec![0xf1, 0];
    let cells = usize::from(display.dimensions().cells());
    for _ in 0..MAX_WORK_CELLS / cells {
        record.extend([0x3c, 0x40, 0x40, 0xc2]);
    }
    let last = record.len();
    record.extend([0x3c, 0x40, 0x40, 0xc2]);
    assert_eq!(
        apply_record(&mut display, &record),
        Err(RecordError {
            kind: RecordErrorKind::WorkLimit,
            offset: last + 3
        })
    );
    assert_eq!(display.snapshot(), before);
    record.truncate(last);
    apply_record(&mut display, &record).unwrap();
    assert_eq!(display.snapshot().cells[0].character, Some('B'));

    let oversized = vec![0; MAX_RECORD_BYTES + 1];
    assert_eq!(
        apply_record(&mut display, &oversized),
        Err(RecordError {
            kind: RecordErrorKind::TooLarge,
            offset: MAX_RECORD_BYTES
        })
    );
}

#[test]
fn preparation_failure_rolls_back_the_screen_and_staged_requests() {
    let mut display = screen();
    let mut record = vec![0x11];
    record.extend(sf(1, &[0xff, 2]));
    record.extend(sf(0x40, &[0, 0xf5, 0xc0, 0xc1]));
    record.extend(sf(1, &[0, 0xf2]));
    let before = display.snapshot();
    let exhausted = RecordError {
        kind: RecordErrorKind::WorkLimit,
        offset: 0,
    };
    let observed = inbound::apply_with(&mut display, &record, |_, effect| match effect {
        Effect::Request(Request::Read { .. }) => Err(exhausted),
        _ => Ok(effect),
    });
    assert_eq!(observed, Err(exhausted));
    assert_eq!(display.snapshot(), before);
}
