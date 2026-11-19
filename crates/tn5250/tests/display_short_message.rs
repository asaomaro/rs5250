//! Short message bodies are valid on the actual GDS path (display-datastream research F40/D22).
use ts5250_tn5250::{
    datastream::{
        DisplayConfig, DisplayState, apply::Progress, effects::Effect, limits::DisplayLimits,
    },
    protocol::gds::{RecordOptions, build_record},
    screen::limits::ScreenLimits,
    terminal_type::ScreenSize,
};

/// Exercise the production GDS boundary rather than an exact vendor scratch-array shape.
fn record(body: &[u8]) -> Vec<u8> {
    build_record(2, body, RecordOptions::default()).unwrap()
}

/// Synthetic connection metadata never opens a transport.
fn state(ccsid: u32) -> DisplayState {
    DisplayState::new(
        DisplayConfig {
            ccsid,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap()
}

/// Help capture zero-pads its owned short message bytes; four digits are not an input requirement (native-display-input F96/D43).
#[test]
fn one_to_three_byte_error_messages_display_and_acknowledge() {
    let limits = ScreenLimits::default();
    for ccsid in [37, 939] {
        for count in 1..=3 {
            for prefix in [vec![], vec![0x20], vec![0x13, 24, 1]] {
                let mut state = state(ccsid);
                let before = state.screen(&limits).unwrap().text(&limits).unwrap();
                let mut body = vec![4, 0x21];
                body.extend_from_slice(&prefix);
                body.extend(std::iter::repeat_n(0xc1, count));
                let applied = state.apply_record(&record(&body)).unwrap();
                assert_eq!(applied.progress, Progress::Complete);
                assert!(
                    applied
                        .effects
                        .iter()
                        .any(|effect| matches!(effect, Effect::ErrorMessage(true)))
                );
                let last_row = applied.screen.row_text(23, &limits).unwrap();
                // The optional attribute occupies one physical slot before text.
                let start = usize::from(prefix.first() == Some(&0x20));
                assert_eq!(&last_row[start..start + count], "A".repeat(count));
                let ack = state.acknowledge_message().unwrap();
                assert!(
                    ack.effects
                        .iter()
                        .any(|effect| matches!(effect, Effect::ErrorMessage(false)))
                );
                assert_eq!(ack.screen.text(&limits).unwrap(), before);
            }
        }
    }
}

/// Extended WEC validates its actual text width while bounded Help capture zero-pads shorter identifiers.
#[test]
fn extended_single_cell_messages_accept_short_records() {
    let limits = ScreenLimits::default();
    for ccsid in [37, 939] {
        let mut state = state(ccsid);
        let applied = state.apply_record(&record(&[4, 0x22, 1, 1, 0xc1])).unwrap();
        assert_eq!(applied.screen.row_text(23, &limits).unwrap()[..1], *"A");
        assert!(
            applied
                .effects
                .iter()
                .any(|effect| matches!(effect, Effect::ErrorMessage(true)))
        );
        state.acknowledge_message().unwrap();
    }
}

/// Real operand truncation still rejects atomically without creating an acknowledgement wait.
#[test]
fn missing_message_operands_preserve_the_previous_screen() {
    let limits = ScreenLimits::default();
    for ccsid in [37, 939] {
        for body in [
            &[4, 0x21][..],
            &[4, 0x21, 0x13][..],
            &[4, 0x21, 0x13, 24][..],
            &[4, 0x22, 1][..],
            &[4, 0x22, 1, 3, 0xc1][..],
        ] {
            let mut state = state(ccsid);
            state
                .apply_record(&record(&[4, 17, 0, 0, 17, 24, 1, 0xc2]))
                .unwrap();
            let before = state.screen(&limits).unwrap().text(&limits).unwrap();
            assert!(state.apply_record(&record(body)).is_err());
            assert_eq!(
                state.screen(&limits).unwrap().text(&limits).unwrap(),
                before
            );
            assert!(state.acknowledge_message().is_err());
        }
    }
}

/// Message save/clear/ack must retain the Unicode state introduced after the control implementation.
#[test]
fn acknowledging_a_short_message_restores_the_saved_four_column_character() {
    use ts5250_tn5250::screen::model::{Columns, PublicContent};

    let limits = ScreenLimits::default();
    let mut state = state(939);
    let original = state
        .apply_record(&record(&[
            4, 17, 0, 0, 17, 24, 1, 21, 0, 12, 0xd9, 0x54, 0x40, 0, 0x34, 0xb0, 0xd8, 0x40, 0xdc,
            0x0b,
        ]))
        .unwrap();
    let before = original.screen.text(&limits).unwrap();
    let message = state.apply_record(&record(&[4, 0x21, 0xc1])).unwrap();
    assert!(
        message
            .screen
            .row_text(23, &limits)
            .unwrap()
            .starts_with('A')
    );
    let restored = state.acknowledge_message().unwrap();
    assert_eq!(restored.screen.text(&limits).unwrap(), before);
    let snapshot = restored.screen.snapshot(&limits).unwrap();
    assert!(matches!(
        snapshot.cells()[1840].content,
        PublicContent::Glyph {
            ch: '𠀋',
            columns: Columns::Four
        }
    ));
    assert!(
        snapshot.cells()[1841..1844]
            .iter()
            .all(|cell| cell.content == PublicContent::Trail)
    );
}

fn screen_reply(applied: &ts5250_tn5250::datastream::apply::Applied) -> &[u8] {
    let mut packets = applied.effects.iter().filter_map(|effect| match effect {
        Effect::SendRecord(reply) => Some(reply),
        _ => None,
    });
    let decoded =
        ts5250_tn5250::protocol::gds::parse_record(packets.next().unwrap().as_slice()).unwrap();
    assert!(packets.next().is_none());
    decoded.data
}

#[test]
fn extended_window_errors_preserve_the_first_following_read_and_restore_the_message_row() {
    use ts5250_tn5250::datastream::input::{InputAction, InputKey, InputOutcome};

    let limits = ScreenLimits::default();
    for (ccsid, alternate, rows, cols) in [
        (37, ScreenSize::Size24x80, 24u8, 80usize),
        (939, ScreenSize::Size27x132, 27u8, 132usize),
    ] {
        for message_row in [6, rows] {
            let mut s =
                DisplayState::new(DisplayConfig { ccsid, alternate }, DisplayLimits::default())
                    .unwrap();
            let geometry = if rows == 24 {
                &[4, 0x40][..]
            } else {
                &[4, 0x20, 0][..]
            };
            let mut initial = geometry.to_vec();
            initial.extend([
                4,
                0x11,
                0,
                8,
                1,
                4,
                0,
                0,
                0,
                message_row,
                0x11,
                message_row,
                2,
                0xc1,
                0xc2,
                0xc3,
                0xc4,
                0xc5,
                0xc6,
                0xc7,
                0xc8,
                0xc9,
            ]);
            let display = s.apply_record(&record(&initial)).unwrap();
            let before = display.screen.snapshot(&limits).unwrap();
            let with_error = [
                4, 0x22, 3, 8, 0x13, 2, 10, 0x20, 0xd1, 0xd2, 0xd3, 0xd4, 0xd5, 4, 0x62,
            ];
            let applied = s.apply_record(&record(&with_error)).unwrap();
            assert!(
                applied
                    .effects
                    .iter()
                    .any(|effect| matches!(effect, Effect::ErrorMessage(true)))
            );
            assert_eq!(applied.status.cursor, cols + 9);
            let reply = screen_reply(&applied);
            let row = (usize::from(message_row) - 1) * cols;
            let cells = &reply[row..row + 10];
            let expected = if message_row == rows {
                [0x20, 0xd1, 0xd2, 0xd3, 0xd4, 0xd5, 0, 0xc7, 0xc8, 0xc9]
            } else {
                [0, 0xc1, 0x20, 0xd1, 0xd2, 0xd3, 0xd4, 0xd5, 0xc8, 0xc9]
            };
            assert_eq!(cells, expected);
            let restored = if message_row == rows {
                let reset = s.input(InputAction::Key(InputKey::Reset)).unwrap();
                assert_eq!(reset.outcome, InputOutcome::Accepted);
                reset.applied
            } else {
                s.acknowledge_message().unwrap()
            };
            assert!(
                restored
                    .effects
                    .iter()
                    .any(|effect| matches!(effect, Effect::ErrorMessage(false)))
            );
            assert!(
                restored
                    .effects
                    .iter()
                    .all(|effect| !matches!(effect, Effect::SendRecord(_)))
            );
            assert_eq!(
                restored.screen.snapshot(&limits).unwrap().cells(),
                before.cells()
            );
        }
    }
}

#[test]
fn extended_window_error_rejects_reversed_columns_without_committing_the_prefix() {
    use ts5250_tn5250::datastream::error::DisplayError;

    let limits = ScreenLimits::default();
    let mut s = state(37);
    s.apply_record(&record(&[4, 0x11, 0, 0, 0x11, 1, 2, 0xc1]))
        .unwrap();
    let before = s.screen(&limits).unwrap().snapshot(&limits).unwrap();
    let attempt = [
        4, 0x11, 0, 0, 0x11, 1, 2, 0xc2, 4, 0x22, 8, 3, 0x20, 0xd1, 0xd2, 0xd3,
    ];
    assert!(matches!(
        s.apply_record(&record(&attempt)),
        Err(DisplayError::InvalidAddress { .. })
    ));
    assert_eq!(
        s.screen(&limits)
            .unwrap()
            .snapshot(&limits)
            .unwrap()
            .cells(),
        before.cells()
    );
    assert!(matches!(
        s.acknowledge_message(),
        Err(DisplayError::NotAwaitingMessage)
    ));
}
