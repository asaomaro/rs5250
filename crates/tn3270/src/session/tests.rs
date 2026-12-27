use std::time::{Duration, Instant};

use crate::{
    datastream::{Aid, FunctionKey},
    edit::{EditError, EditKey, EditReason},
    geometry::{Dimensions, Model},
    screen::{CellKind, Screen},
    telnet::{Mode, TelnetError},
    terminal::{HostProfile, TerminalOptions},
};

use super::{IbmIKey, Session, SessionError, SessionEvent};

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut result = Vec::new();
    for &byte in payload {
        result.push(byte);
        if byte == 0xff {
            result.push(byte);
        }
    }
    result.extend([0xff, 0xef]);
    result
}

fn basic(model: Model, ccsid: u32, profile: HostProfile, now: Instant) -> Session {
    let mut session = Session::new(TerminalOptions::new(model, ccsid, profile).unwrap()).unwrap();
    let events = session
        .receive(&[255, 253, 25, 255, 251, 25, 255, 253, 0, 255, 251, 0], now)
        .unwrap();
    assert_eq!(events.len(), 4);
    assert_eq!(session.mode(), Mode::Basic3270);
    session
}

fn enhanced(profile: HostProfile, now: Instant) -> Session {
    let mut session = Session::new(TerminalOptions::new(Model::Two, 37, profile).unwrap()).unwrap();
    let mut setup = vec![255, 253, 40, 255, 250, 40, 8, 2, 255, 240];
    setup.extend([255, 250, 40, 2, 4]);
    setup.extend(b"IBM-3278-2-E");
    setup.extend([255, 240, 255, 250, 40, 3, 4, 255, 240]);
    assert_eq!(session.receive(&setup, now).unwrap().len(), 3);
    assert_eq!(session.mode(), Mode::Extended3270);
    session
}

fn deliver(session: &mut Session, record: &[u8], now: Instant) -> Vec<SessionEvent> {
    session.receive(&frame(record), now).unwrap()
}

fn standard_fields(session: &mut Session, now: Instant) {
    deliver(
        session,
        &[
            0xf5, 0xc2, 0x1d, 0xc0, 0x13, 0xc1, 0xc2, 0xc3, 0xc4, 0x1d, 0xe0, 0xe7, 0x1d, 0xc0,
            0xc5, 0xc6, 0x1d, 0xe0,
        ],
        now,
    );
}

fn characters(session: &Session, positions: std::ops::Range<usize>) -> Vec<Option<char>> {
    session.view().screen.cells[positions]
        .iter()
        .map(|cell| cell.character)
        .collect()
}

#[test]
fn edits_respect_the_host_lock_protection_and_committed_prefixes() {
    let now = Instant::now();
    let mut session = basic(Model::Two, 37, HostProfile::Generic, now);
    assert_eq!(
        session.type_text("A"),
        Err(EditError {
            reason: EditReason::Locked,
            applied: 0
        })
    );
    standard_fields(&mut session, now);
    assert!(!session.field_at(1).unwrap().attributes.is_modified());
    let generation = session.view().generation;
    assert_eq!(
        session.type_text("XYZVN"),
        Err(EditError {
            reason: EditReason::Full,
            applied: 4
        })
    );
    assert_eq!(
        characters(&session, 1..5),
        [Some('X'), Some('Y'), Some('Z'), Some('V')]
    );
    assert!(session.field_at(1).unwrap().attributes.is_modified());
    assert_eq!(session.view().generation, generation + 1);
    assert_eq!(session.view().screen.cursor, 6);
    assert_eq!(
        session.type_text("N"),
        Err(EditError {
            reason: EditReason::Protected,
            applied: 0
        })
    );
    assert_eq!(characters(&session, 6..7), [Some('X')]);
    assert_eq!(
        session.set_cursor(0, 80),
        Err(SessionError::InvalidPosition)
    );

    session.set_cursor(0, 1).unwrap();
    assert_eq!(
        session.type_text("B🙂C"),
        Err(EditError {
            reason: EditReason::Encoding,
            applied: 1
        })
    );
    assert_eq!(characters(&session, 1..3), [Some('B'), Some('Y')]);
    let frame = session.send_aid(Aid::Enter).unwrap();
    assert_eq!(
        &frame.expose()[..9],
        &[0x7d, 0x40, 0xc2, 0x11, 0x40, 0xc1, 0xc2, 0xe8, 0xe9]
    );
    assert_eq!(
        session.edit(EditKey::Delete),
        Err(SessionError::Edit(EditReason::Locked))
    );
}

#[test]
fn sbcs_movement_does_not_modify_and_acs_deletion_shapes_are_distinct() {
    let now = Instant::now();
    for (key, cursor, expected) in [
        (EditKey::Left, 2, ['A', 'B', 'C', 'D'].map(Some)),
        (
            EditKey::Backspace,
            2,
            [Some('A'), Some('C'), Some('D'), None],
        ),
        (EditKey::Delete, 3, [Some('A'), Some('B'), Some('D'), None]),
        (EditKey::Erase, 2, [Some('A'), None, Some('C'), Some('D')]),
        (EditKey::EraseEof, 3, [Some('A'), Some('B'), None, None]),
        (EditKey::EraseInput, 1, [None; 4]),
    ] {
        let mut session = basic(Model::Two, 37, HostProfile::Generic, now);
        standard_fields(&mut session, now);
        session.set_cursor(0, 3).unwrap();
        session.edit(key).unwrap();
        assert_eq!(session.view().screen.cursor, cursor);
        assert_eq!(characters(&session, 1..5), expected);
        assert_eq!(
            session.field_at(1).unwrap().attributes.is_modified(),
            !matches!(key, EditKey::Left | EditKey::EraseInput)
        );
        assert_eq!(characters(&session, 6..7), [Some('X')]);
    }
}

#[test]
fn field_keys_wrap_skip_protected_fields_and_mark_only_the_edited_field() {
    let now = Instant::now();
    let mut session = basic(Model::Two, 37, HostProfile::Generic, now);
    standard_fields(&mut session, now);
    let fields = session.view().screen.fields;
    assert_eq!(
        fields
            .iter()
            .map(|field| (field.position, field.length))
            .collect::<Vec<_>>(),
        [(0, 4), (5, 1), (7, 2), (10, 1909)]
    );
    for (key, cursor) in [
        (EditKey::Home, 1),
        (EditKey::Tab, 8),
        (EditKey::Right, 9),
        (EditKey::BackTab, 8),
        (EditKey::BackTab, 1),
        (EditKey::Up, 1841),
        (EditKey::Down, 1),
        (EditKey::NewLine, 1),
    ] {
        session.edit(key).unwrap();
        assert_eq!(session.view().screen.cursor, cursor, "{key:?}");
    }
    session.edit(EditKey::Dup).unwrap();
    assert_eq!(session.view().screen.cursor, 8);
    assert_eq!(characters(&session, 1..2), [Some('*')]);
    assert!(session.field_at(1).unwrap().attributes.is_modified());
    assert!(!session.field_at(8).unwrap().attributes.is_modified());
    session.edit(EditKey::FieldMark).unwrap();
    assert_eq!(characters(&session, 8..9), [Some(';')]);
    assert_eq!(session.view().screen.cursor, 9);
}

#[test]
fn insert_requires_room_before_writing_any_slot() {
    let now = Instant::now();
    let mut session = basic(Model::Two, 37, HostProfile::Generic, now);
    standard_fields(&mut session, now);
    session.edit(EditKey::Insert(true)).unwrap();
    let before = session.view();
    assert_eq!(
        session.type_text("Z"),
        Err(EditError {
            reason: EditReason::Full,
            applied: 0
        })
    );
    assert_eq!(session.view(), before);
    session.set_cursor(0, 4).unwrap();
    session.edit(EditKey::EraseEof).unwrap();
    session.set_cursor(0, 2).unwrap();
    assert_eq!(session.type_text("Z"), Ok(1));
    assert_eq!(characters(&session, 1..5), ['A', 'Z', 'B', 'C'].map(Some));
    session.send_aid(Aid::Enter).unwrap();
    assert!(!session.view().insert_mode);
}

fn mixed(now: Instant, length: u8) -> Session {
    let mut session = basic(Model::Two, 939, HostProfile::Generic, now);
    let end = Dimensions::PRIMARY
        .encode_address(u16::from(length) + 1)
        .unwrap();
    let bytes = [
        0xf5, 0xc2, 0x29, 2, 0xc0, 0xc0, 0xfe, 1, 0x13, 0x11, end[0], end[1], 0x1d, 0xe0,
    ];
    deliver(&mut session, &bytes, now);
    session
}

#[test]
fn normal_input_replaces_apl_charset_in_display_and_aid() {
    let now = Instant::now();
    for (field, graphics) in [
        (
            &[0x29, 2, 0xc0, 0xc0, 0xfe, 1][..],
            &[0x28, 0x43, 0xf1, 0xc5, 0xc4, 0xc5, 0xc4, 0x28, 0, 0][..],
        ),
        (
            &[0x29, 3, 0xc0, 0xc0, 0xfe, 1, 0x43, 0xf1],
            &[0xc5, 0xc4, 0xc5, 0xc4],
        ),
        (
            &[0x29, 2, 0xc0, 0xc0, 0xfe, 1],
            &[0x08, 0xc5, 0x08, 0xc4, 0x08, 0xc5, 0x08, 0xc4],
        ),
    ] {
        for (text, wire, kinds) in [
            ("A", &[0xc1][..], &[CellKind::Single][..]),
            (
                "日",
                &[0x0e, 0x45, 0x62, 0x0f],
                &[
                    CellKind::ShiftOut,
                    CellKind::DbcsLead,
                    CellKind::DbcsTrail,
                    CellKind::ShiftIn,
                ],
            ),
        ] {
            for insert in [false, true] {
                let mut session = basic(Model::Two, 939, HostProfile::Generic, now);
                let mut write = vec![0xf5, 0xc2];
                write.extend(field);
                write.extend(graphics);
                write.extend([0x11, 0x40, 0xc1, 0x13, 0x11, 0x40, 0x4c, 0x1d, 0xe0]);
                deliver(&mut session, &write, now);
                let before = session.view();
                session.edit(EditKey::Insert(insert)).unwrap();
                assert_eq!(session.type_text(text), Ok(1));
                let after = session.view();
                for (cell, kind) in after.screen.cells[1..].iter().zip(kinds) {
                    assert_eq!(cell.kind, *kind);
                }
                let character_cell = if text == "A" { 1 } else { 2 };
                assert_eq!(
                    after.screen.cells[character_cell].character,
                    text.chars().next()
                );
                if insert {
                    assert_eq!(after.screen.cells[1 + kinds.len()], before.screen.cells[1]);
                }
                let aid = session.send_aid(Aid::Enter).unwrap();
                assert_eq!(&aid.expose()[6..][..wire.len()], wire);
            }
        }
    }
}

#[test]
fn mixed_dbcs_input_extends_one_shift_run_and_failed_wide_scalar_is_atomic() {
    let now = Instant::now();
    let mut session = mixed(now, 6);
    assert_eq!(
        session.type_text("日本語"),
        Err(EditError {
            reason: EditReason::Full,
            applied: 2
        })
    );
    let view = session.view();
    let kinds = view.screen.cells[1..7]
        .iter()
        .map(|cell| cell.kind)
        .collect::<Vec<_>>();
    assert_eq!(
        kinds,
        [
            CellKind::ShiftOut,
            CellKind::DbcsLead,
            CellKind::DbcsTrail,
            CellKind::DbcsLead,
            CellKind::DbcsTrail,
            CellKind::ShiftIn
        ]
    );
    assert_eq!(view.screen.cursor, 6);
    assert_eq!(
        characters(&session, 2..6),
        [Some('日'), None, Some('本'), None]
    );
    assert_eq!(
        session.type_text("A"),
        Err(EditError {
            reason: EditReason::Full,
            applied: 0
        })
    );
    assert_eq!(session.view(), view);
    session.edit(EditKey::Backspace).unwrap();
    assert_eq!(session.view().screen.cursor, 4);
    assert_eq!(session.view().screen.cells[4].kind, CellKind::ShiftIn);
    session.edit(EditKey::Backspace).unwrap();
    assert_eq!(session.view().screen.cursor, 1);
    assert!(
        session.view().screen.cells[1..7]
            .iter()
            .all(|cell| cell.kind == CellKind::Single)
    );
}

#[test]
fn pure_dbcs_pair_alignment_survives_row_boundaries_and_atomic_insert() {
    let now = Instant::now();
    let mut session = basic(Model::Two, 939, HostProfile::Generic, now);
    deliver(
        &mut session,
        &[
            0xf5, 0xc2, 0x11, 0xc1, 0x4e, 0x29, 2, 0xc0, 0xc0, 0x43, 0xf8, 0x13, 0x11, 0xc1, 0xd5,
            0x1d, 0xe0,
        ],
        now,
    );
    assert_eq!(session.view().screen.cursor, 79);
    assert_eq!(
        session.type_text("A"),
        Err(EditError {
            reason: EditReason::FieldType,
            applied: 0
        })
    );
    assert_eq!(session.type_text("日"), Ok(1));
    assert_eq!(session.view().screen.cursor, 81);
    session.edit(EditKey::Left).unwrap();
    assert_eq!(session.view().screen.cursor, 79);
    session.edit(EditKey::Right).unwrap();
    assert_eq!(session.view().screen.cursor, 81);
    session.set_cursor(1, 0).unwrap();
    let before = session.view();
    assert_eq!(
        session.type_text("本"),
        Err(EditError {
            reason: EditReason::InvalidGlyphBoundary,
            applied: 0
        })
    );
    assert_eq!(
        session.edit(EditKey::Delete),
        Err(SessionError::Edit(EditReason::InvalidGlyphBoundary))
    );
    assert_eq!(session.view(), before);
    session.set_cursor(0, 79).unwrap();
    session.edit(EditKey::Insert(true)).unwrap();
    assert_eq!(session.type_text("本"), Ok(1));
    assert_eq!(
        characters(&session, 79..83),
        [Some('本'), None, Some('日'), None]
    );
}

#[test]
fn hidden_mixed_field_keeps_the_edit_geometry_but_diagnostics_hide_text() {
    let now = Instant::now();
    let mut session = basic(Model::Two, 939, HostProfile::Generic, now);
    deliver(
        &mut session,
        &[
            0xf5, 0xc2, 0x29, 2, 0xc0, 0xcc, 0xfe, 1, 0x13, 0x11, 0x40, 0xc7, 0x1d, 0xe0,
        ],
        now,
    );
    assert_eq!(session.type_text("日本"), Ok(2));
    let view = session.view();
    assert!(
        view.screen.cells[1..7]
            .iter()
            .all(|cell| cell.kind == CellKind::Hidden && cell.character.is_none())
    );
    assert!(!format!("{view:?}").contains('日'));
    session.edit(EditKey::Backspace).unwrap();
    assert_eq!(session.view().screen.cursor, 4);
    let sent = session.send_aid(Aid::Enter).unwrap();
    assert!(
        sent.expose()
            .windows(4)
            .any(|bytes| bytes == [0x0e, 0x45, 0x62, 0x0f])
    );
}

#[test]
fn ibm_i_function_sequence_waits_for_restore_and_cancels_exactly_at_deadline() {
    let now = Instant::now();
    let timeout = Duration::from_secs(2);
    let key = FunctionKey::new(3).unwrap();
    let mut session = basic(Model::Two, 37, HostProfile::IbmI, now);
    standard_fields(&mut session, now);
    assert_eq!(
        session.send_function(key, now, Duration::ZERO),
        Err(SessionError::InvalidTimeout)
    );
    assert_eq!(
        session.send_function(key, now, timeout).unwrap().expose(),
        &[0x6c, 255, 239]
    );
    assert_eq!(session.pending_key_deadline(), Some(now + timeout));
    assert_eq!(
        session.send_aid(Aid::Enter),
        Err(SessionError::KeyAlreadyPending)
    );
    let quiet = deliver(&mut session, &[0xf1, 0], now + Duration::from_millis(100));
    assert!(
        matches!(quiet.as_slice(), [SessionEvent::Screen(view)] if view.pending_key == Some(key))
    );
    let got = deliver(&mut session, &[0xf1, 2], now + Duration::from_millis(500));
    let [
        SessionEvent::DeferredFunction { data: pf, .. },
        SessionEvent::Screen(view),
    ] = got.as_slice()
    else {
        panic!("second stage ordering");
    };
    assert_eq!(&pf.expose()[..3], &[0xf3, 0x40, 0xc1]);
    assert!(view.keyboard_locked);
    assert_eq!(view.pending_key, None);
    assert_eq!(view.generation, session.view().generation);

    deliver(&mut session, &[0xf1, 2], now);
    session.send_function(key, now, timeout).unwrap();
    let late = deliver(&mut session, &[0xf1, 2], now + timeout);
    assert!(
        matches!(late.as_slice(), [SessionEvent::FunctionKeyExpired(expired), SessionEvent::Screen(view)]
        if *expired == key && !view.keyboard_locked && view.pending_key.is_none())
    );
    assert_eq!(session.poll_deadline(now + timeout), None);
}

#[test]
fn direct_keys_and_ibm_i_special_mappings_have_the_expected_bytes() {
    let now = Instant::now();
    let mut generic = basic(Model::Two, 37, HostProfile::Generic, now);
    standard_fields(&mut generic, now);
    assert_eq!(
        generic.send_ibm_i_key(IbmIKey::Attention),
        Err(SessionError::UnsupportedHostKey)
    );
    assert_eq!(
        generic
            .send_function(FunctionKey::new(1).unwrap(), now, Duration::ZERO)
            .unwrap()
            .expose()[0],
        0xf1
    );
    let mut host = basic(Model::Two, 37, HostProfile::IbmI, now);
    for (label, code) in [
        (IbmIKey::Attention, 0xf9),
        (IbmIKey::SystemRequest, 0x7b),
        (IbmIKey::Help, 0xf1),
        (IbmIKey::Print, 0xf4),
    ] {
        standard_fields(&mut host, now);
        assert_eq!(host.send_ibm_i_key(label).unwrap().expose()[0], code);
    }
    standard_fields(&mut host, now);
    assert_eq!(
        host.send_function(FunctionKey::new(24).unwrap(), now, Duration::ZERO)
            .unwrap()
            .expose()[0],
        0x4c
    );
}

#[test]
fn nvt_is_a_distinct_mode_and_interrupts_an_incomplete_key() {
    let now = Instant::now();
    let mut session = enhanced(HostProfile::IbmI, now);
    deliver(&mut session, &[0, 0, 0, 0, 0, 0xf5, 2, 0xc1], now);
    let key = FunctionKey::new(7).unwrap();
    let begun = session
        .send_function(key, now, Duration::from_secs(2))
        .unwrap();
    assert_eq!(begun.expose(), &[0, 0, 0, 0, 0, 0x6c, 255, 239]);
    let events = deliver(&mut session, &[5, 0, 0, 0, 0, 0xf5, 0xff], now);
    let [
        SessionEvent::FunctionKeyInterrupted(unfinished),
        SessionEvent::Screen(view),
        SessionEvent::Nvt { data, reset: true },
    ] = events.as_slice()
    else {
        panic!("unexpected NVT transition");
    };
    assert_eq!(*unfinished, key);
    assert_eq!(view.mode, Mode::ExtendedNvt);
    assert!(view.keyboard_locked);
    assert_eq!(view.screen.cells[0].character, None);
    assert_eq!(data.expose(), &[0xf5, 0xff]);
    assert_eq!(
        session.send_nvt(b"x").unwrap().expose(),
        &[5, 0, 0, 0, 0, b'x', 255, 239]
    );
    assert_eq!(
        session.type_text("A"),
        Err(EditError {
            reason: EditReason::WrongMode,
            applied: 0
        })
    );
    deliver(&mut session, &[0, 0, 0, 0, 0, 0xf5, 2, 0xc2], now);
    assert_eq!(session.mode(), Mode::Extended3270);
    assert_eq!(characters(&session, 0..1), [Some('B')]);
    assert_eq!(session.pending_key_deadline(), None);
}

#[test]
fn transport_chunks_preserve_order_and_fatal_records_retire_pending_work() {
    let now = Instant::now();
    let mut session = basic(Model::Two, 37, HostProfile::IbmI, now);
    let query = frame(&[0x11, 0, 0, 1, 0xff, 2]);
    let (head, tail) = query.split_at(query.len() - 1);
    assert!(session.receive(head, now).unwrap().is_empty());
    assert!(
        matches!(session.receive(tail,now).unwrap().as_slice(),[SessionEvent::Send(_),SessionEvent::Screen(view)] if view.keyboard_locked)
    );
    standard_fields(&mut session, now);
    session
        .send_function(FunctionKey::new(2).unwrap(), now, Duration::from_secs(1))
        .unwrap();
    let mut record = frame(&[0xf1, 2]);
    record.extend(frame(&[0xf1, 2, 0x11, 0x40]));
    let failure = session.receive(&record, now).unwrap_err();
    assert!(matches!(failure.error, SessionError::Record(_)));
    let [
        SessionEvent::DeferredFunction { data: pf, .. },
        SessionEvent::Screen(committed),
    ] = failure.events.as_slice()
    else {
        panic!("confirmed prefix of the socket read was lost");
    };
    assert_eq!(pf.expose()[0], 0xf2);
    assert_eq!(committed.pending_key, None);
    assert_eq!(session.mode(), Mode::Closed);
    assert!(session.view().keyboard_locked);
    assert!(session.view().pending_key.is_none());
    assert!(
        session
            .view()
            .screen
            .cells
            .iter()
            .all(|cell| cell.character.is_none())
    );
    assert_eq!(
        session.receive(&[], now).unwrap_err().error,
        SessionError::Closed
    );
    assert_eq!(
        session.type_text("A"),
        Err(EditError {
            reason: EditReason::Closed,
            applied: 0
        })
    );
}

#[test]
fn eof_classifies_partial_records_and_close_drops_pending_keys() {
    let now = Instant::now();
    let mut pending = basic(Model::Two, 37, HostProfile::IbmI, now);
    standard_fields(&mut pending, now);
    pending
        .send_function(FunctionKey::new(5).unwrap(), now, Duration::from_secs(1))
        .unwrap();
    assert_eq!(pending.finish(), Ok(()));
    assert_eq!(pending.pending_key_deadline(), None);
    assert_eq!(pending.mode(), Mode::Closed);

    let mut broken = basic(Model::Two, 37, HostProfile::Generic, now);
    broken.receive(&[0xf1, 0xc2], now).unwrap();
    assert_eq!(
        broken.finish(),
        Err(SessionError::Telnet(TelnetError::TruncatedRecord))
    );
    assert_eq!(broken.mode(), Mode::Closed);

    let untouched = Screen::new(Model::Two, 37).unwrap().snapshot();
    assert_eq!(broken.view().screen, untouched);
}

#[test]
fn session_bounds_transient_snapshot_and_greeting_work() {
    let now = Instant::now();
    let mut session = basic(Model::Five, 37, HostProfile::Generic, now);
    let mut records = frame(&[0x7e, 2, 0xc1]);
    records.extend(frame(&[0xf1, 0, 0xc2]).repeat(200));
    let failure = session.receive(&records, now).unwrap_err();
    assert_eq!(failure.error, SessionError::WorkLimit);
    assert!(!failure.events.is_empty());
    assert!(
        failure
            .events
            .iter()
            .all(|event| matches!(event, SessionEvent::Screen(_)))
    );
    assert_eq!(session.mode(), Mode::Closed);
    let mut greeting =
        Session::new(TerminalOptions::new(Model::Two, 37, HostProfile::Generic).unwrap()).unwrap();
    let failure = greeting.receive(&[b'X'; 513], now).unwrap_err();
    assert_eq!(failure.error, SessionError::WorkLimit);
    assert_eq!(failure.events.len(), 512);
    assert_eq!(greeting.mode(), Mode::Closed);
}

#[test]
fn wrapping_to_the_same_input_field_cannot_overwrite_this_calls_prefix() {
    let now = Instant::now();
    let mut session = basic(Model::Two, 37, HostProfile::Generic, now);
    deliver(
        &mut session,
        &[0xf5, 2, 0x1d, 0xc0, 0x13, 0x11, 0x40, 0xc4, 0x1d, 0xf0],
        now,
    );
    assert_eq!(
        session.type_text("ABCD"),
        Err(EditError {
            reason: EditReason::Full,
            applied: 3
        })
    );
    assert_eq!(characters(&session, 1..4), ['A', 'B', 'C'].map(Some));
    assert_eq!(session.view().screen.cursor, 1);
}

#[test]
fn mixed_single_byte_insertion_cannot_split_an_existing_double_byte_area() {
    let now = Instant::now();
    let mut session = mixed(now, 12);
    assert_eq!(session.type_text("日本"), Ok(2));
    session.set_cursor(0, 2).unwrap();
    session.edit(EditKey::Insert(true)).unwrap();
    let before = session.view();
    assert_eq!(
        session.type_text("A"),
        Err(EditError {
            reason: EditReason::InvalidGlyphBoundary,
            applied: 0
        })
    );
    assert_eq!(session.view(), before);
    assert_eq!(session.type_text("語"), Ok(1));
    assert_eq!(
        characters(&session, 2..8),
        [Some('語'), None, Some('日'), None, Some('本'), None]
    );
}

#[test]
fn eof_in_an_sa_span_does_not_create_a_shift_in_from_another_run() {
    let now = Instant::now();
    let mut session = mixed(now, 14);
    deliver(
        &mut session,
        &[
            0xf1, 0, 0x28, 0x43, 0xf8, 0x45, 0x62, 0x28, 0, 0, 0x0e, 0x45, 0x62, 0x0f,
        ],
        now,
    );
    session.edit(EditKey::EraseEof).unwrap();
    let view = session.view();
    assert!(
        !view.screen.cells[1..15]
            .iter()
            .any(|cell| cell.kind == CellKind::ShiftIn)
    );
    assert!(
        view.screen.cells[1..15]
            .iter()
            .all(|cell| cell.character.is_none())
    );
}

#[test]
fn clearing_an_already_empty_field_preserves_the_tag_and_generation() {
    let now = Instant::now();
    let mut session = mixed(now, 8);
    let before = session.view();
    session.edit(EditKey::EraseEof).unwrap();
    session.edit(EditKey::EraseInput).unwrap();
    assert_eq!(session.view(), before);
    assert!(!session.field_at(1).unwrap().attributes.is_modified());
}

#[test]
fn double_byte_marker_keys_match_acs_width_glyph_and_wire_form() {
    let now = Instant::now();
    for (key, glyph, code) in [(EditKey::Dup, '＊', 0x1c), (EditKey::FieldMark, '；', 0x1e)] {
        let mut session = basic(Model::Two, 939, HostProfile::Generic, now);
        deliver(
            &mut session,
            &[
                0xf5, 0xc2, 0x29, 2, 0xc0, 0xc0, 0x43, 0xf8, 0x13, 0x11, 0x40, 0xc7, 0x1d, 0xe0,
            ],
            now,
        );
        session.edit(key).unwrap();
        assert_eq!(session.view().screen.cursor, 3);
        assert_eq!(characters(&session, 1..3), [Some(glyph), None]);
        let enter = session.send_aid(Aid::Enter).unwrap();
        assert_eq!(
            enter.expose(),
            [0x7d, 0x40, 0xc3, 0x11, 0x40, 0xc1, code, 0xff, 0xef]
        );
    }
}

#[test]
fn a_late_error_does_not_remove_a_prior_valid_frame_or_view() {
    let now = Instant::now();
    let mut unsplit = basic(Model::Two, 37, HostProfile::Generic, now);
    let mut split = basic(Model::Two, 37, HostProfile::Generic, now);
    let valid = frame(&[0x11, 0, 0, 1, 0xff, 2]);
    let invalid = frame(&[0xf5, 0xc2, 0x11]);
    let expected = split.receive(&valid, now).unwrap();
    let split_failure = split.receive(&invalid, now).unwrap_err();
    let mut joined = valid;
    joined.extend(invalid);
    let joint_failure = unsplit.receive(&joined, now).unwrap_err();
    assert_eq!(joint_failure.error, split_failure.error);
    assert_eq!(joint_failure.events, expected);
    assert!(split_failure.events.is_empty());
    assert_eq!(unsplit.mode(), Mode::Closed);
}

#[test]
fn failure_to_frame_an_aid_keeps_the_old_screen_and_keyboard() {
    let mut session =
        Session::new(TerminalOptions::new(Model::Two, 37, HostProfile::Generic).unwrap()).unwrap();
    session.screen.keyboard_locked = false;
    session
        .screen
        .write_data(0, 0xc1, crate::screen::ExtendedAttributes::default(), false);
    let before = session.view();
    assert_eq!(
        session.queue_aid(Aid::Clear),
        Err(SessionError::Telnet(TelnetError::WrongMode))
    );
    assert_eq!(session.view(), before);
    assert_eq!(session.screen.aid, 0x60);
}

#[test]
fn tiny_nvt_events_are_charged_for_the_owned_record_allocation() {
    let now = Instant::now();
    let mut session = enhanced(HostProfile::Generic, now);
    let records = frame(&[5, 0, 0, 0, 0, b'X']).repeat(40);
    let failure = session.receive(&records, now).unwrap_err();
    assert_eq!(failure.error, SessionError::WorkLimit);
    let stored_bytes: usize = failure
        .events
        .iter()
        .filter_map(|event| match event {
            SessionEvent::Nvt { data, .. } => Some(data.retained_bytes()),
            _ => None,
        })
        .sum();
    assert!(stored_bytes > 1_000_000 && stored_bytes <= 2 * 1024 * 1024);
    assert_eq!(session.mode(), Mode::Closed);
}

#[test]
fn erase_input_clears_data_preserves_extended_attributes_resets_mdt_and_omits_sba() {
    let now = Instant::now();
    let mut session = basic(Model::Two, 37, HostProfile::Generic, now);
    // Field 1 (pos 0, unprotected + MDT=1): "AB" with character-level color (0x42=0xF2 red)
    // Field 2 (pos 3, protected + MDT=1): "P"
    // Field 3 (pos 5, unprotected + MDT=1, already empty): 2 null cells
    // Field 4 (pos 8, protected): remainder
    deliver(
        &mut session,
        &[
            0xf5, 0xc2, // EW, WCC reset+unlock
            0x1d, 0xc1, // SF unprotected + MDT
            0x28, 0x42, 0xf2, // SA color = red (0xF2)
            0xc1, 0xc2, // 'A', 'B'
            0x28, 0x00, 0x00, // SA reset
            0x1d, 0xe1, // SF protected + MDT
            0xd7, // 'P'
            0x1d, 0xc1, // SF unprotected + MDT (empty)
            0x00, 0x00, // 2 nulls
            0x1d, 0xe0, // SF protected
        ],
        now,
    );
    assert!(session.field_at(1).unwrap().attributes.is_modified());
    assert!(session.field_at(4).unwrap().attributes.is_modified());
    assert!(session.field_at(6).unwrap().attributes.is_modified());
    assert_eq!(characters(&session, 1..3), [Some('A'), Some('B')]);
    let before_color = session.view().screen.cells[1].attributes.foreground;
    assert_eq!(before_color, 0xf2);

    session.edit(EditKey::EraseInput).unwrap();

    // Unprotected data cleared, protected data untouched
    assert_eq!(characters(&session, 1..3), [None, None]);
    assert_eq!(characters(&session, 4..5), [Some('P')]);
    // Character-level extended attributes preserved on erased cells
    assert_eq!(session.view().screen.cells[1].attributes.foreground, 0xf2);
    assert_eq!(session.view().screen.cells[2].attributes.foreground, 0xf2);
    // MDT reset to false on both populated and pre-modified empty unprotected fields
    assert!(!session.field_at(1).unwrap().attributes.is_modified());
    assert!(!session.field_at(6).unwrap().attributes.is_modified());
    // Protected field keeps its MDT
    assert!(session.field_at(4).unwrap().attributes.is_modified());

    // Subsequent Enter sends SBA only for the protected field (pos 4), not for the erased unprotected fields
    let aid = session.send_aid(Aid::Enter).unwrap();
    // 0x7d (Enter), cursor pos 1 (0x40, 0xc1), SBA pos 4 (0x11, 0x40, 0xc4), 'P' (0xd7), IAC EOR
    assert_eq!(
        aid.expose(),
        &[0x7d, 0x40, 0xc1, 0x11, 0x40, 0xc4, 0xd7, 0xff, 0xef]
    );
}
