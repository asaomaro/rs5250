//! Native public input contracts need no private plane API, host, vendor runtime, Node or GUI.
use ts5250_tn5250::{
    aid_keys::AidKey,
    datastream::{
        DisplayConfig, DisplayState,
        error::DisplayError,
        input::{InputAction, InputBlock, InputKey, InputOutcome},
        limits::DisplayLimits,
    },
    protocol::gds::{RecordOptions, build_record},
    screen::limits::ScreenLimits,
    terminal_type::ScreenSize,
};

/// Synthetic unlocked field with READ context is a complete native caller setup.
fn state() -> DisplayState {
    let mut state = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    state
        .apply_record(
            &build_record(
                2,
                &[
                    4, 64, 4, 17, 0, 8, 17, 1, 2, 29, 0x40, 0, 32, 0, 4, 19, 1, 3, 4, 0x42, 0, 0,
                ],
                RecordOptions::default(),
            )
            .unwrap(),
        )
        .unwrap();
    state
}
/// A caller receives one simultaneous screen/status/effects result; the next locked action is explicitly ignored.
#[test]
fn typed_character_move_and_aid_are_observable_without_private_getters() {
    let mut state = state();
    let result = state.input(InputAction::Character('A')).unwrap();
    assert_eq!(result.outcome, InputOutcome::Accepted);
    assert_eq!(result.applied.status, state.input_status());
    assert!(
        result
            .applied
            .screen
            .text(&ScreenLimits::default())
            .unwrap()
            .contains('A')
    );
    state
        .input(InputAction::MoveTo { row: 0, column: 2 })
        .unwrap();
    let result = state.input(InputAction::Aid(AidKey::Enter)).unwrap();
    assert_eq!(result.outcome, InputOutcome::Accepted);
    assert_eq!(result.applied.aid.input_record, Some(0));
    assert!(matches!(
        result.applied.effects.as_ref(),
        [ts5250_tn5250::datastream::effects::Effect::SendRecord(_)]
    ));
    assert_eq!(result.queued_aid, None);
    assert!(state.input_status().locked);
    assert_eq!(
        state
            .input(InputAction::Key(InputKey::Delete))
            .unwrap()
            .outcome,
        InputOutcome::Ignored(InputBlock::Locked)
    );
}
/// Failed requests and redacted diagnostics cannot expose submitted characters or silently move the committed caret.
#[test]
fn rejected_coordinate_and_pending_record_preserve_public_state() {
    let mut state = state();
    let before = state.input_status();
    assert!(
        state
            .input(InputAction::MoveTo { row: 24, column: 0 })
            .is_err()
    );
    assert_eq!(state.input_status(), before);
    assert!(!format!("{:?}", InputAction::Character('秘')).contains('秘'));
    state
        .apply_record(
            &build_record(2, &[4, 0x21, 0xf0, 4, 17, 0, 8], RecordOptions::default()).unwrap(),
        )
        .unwrap();
    let before = state.input_status();
    assert!(matches!(
        state.input(InputAction::Key(InputKey::Reset)),
        Err(DisplayError::Busy)
    ));
    assert_eq!(state.input_status(), before);
}

/// An unrelated reply and a later actual READ must remain separate from the local AID's admission.
#[test]
fn queued_aid_is_bound_to_the_read_reply_and_not_to_an_unrelated_effect() {
    use ts5250_tn5250::datastream::effects::{Effect, QueryKind};
    let mut display = state();
    let apply = |display: &mut DisplayState, orders: &[u8]| {
        display
            .apply_record(&build_record(2, orders, RecordOptions::default()).unwrap())
            .unwrap()
    };
    apply(&mut display, &[4, 0xf3, 0, 4, 0xd9, 0x71]);
    let pressed = display.input(InputAction::Aid(AidKey::Enter)).unwrap();
    let id = pressed.queued_aid.unwrap();
    assert_eq!(pressed.applied.aid.pending, Some(id));
    assert_eq!(pressed.applied.aid.input_record, None);
    assert_eq!(pressed.applied.aid.queued_record, None);
    assert!(pressed.applied.effects.is_empty());

    let unrelated = apply(&mut display, &[4, 0xf3, 0, 5, 0xd9, 0x70, 0]);
    assert_eq!(unrelated.aid.pending, Some(id));
    assert_eq!(unrelated.aid.queued_record, None);
    let ready = apply(&mut display, &[4, 0xf3, 0, 5, 0xd9, 0x70, 0, 4, 0x42, 0, 0]);
    assert_eq!(ready.aid.pending, None);
    let sent = ready.aid.queued_record.unwrap();
    assert_eq!(sent.id, id);
    assert_eq!(sent.effect, 1);
    assert!(matches!(
        ready.effects.as_ref(),
        [
            Effect::QueryRequest(QueryKind::DeviceCapabilities),
            Effect::SendRecord(_)
        ]
    ));
    let next = apply(&mut display, &[4, 17, 0, 8]);
    assert_eq!(next.aid.queued_record, None);
    let pressed_again = display.input(InputAction::Aid(AidKey::Enter)).unwrap();
    assert_ne!(pressed_again.queued_aid.unwrap(), id);
}

/// A raw AID recovered from a host save has no authority to report completion of a local command.
#[test]
fn restoring_the_same_aid_byte_invalidates_the_local_input_identity() {
    use ts5250_tn5250::{datastream::effects::Effect, protocol::gds::parse_record};
    let mut display = state();
    let apply = |display: &mut DisplayState, orders: &[u8]| {
        display
            .apply_record(&build_record(2, orders, RecordOptions::default()).unwrap())
            .unwrap()
    };
    apply(&mut display, &[4, 0xf3, 0, 4, 0xd9, 0x71]);
    let pressed = display.input(InputAction::Aid(AidKey::Enter)).unwrap();
    let id = pressed.queued_aid.unwrap();
    let saved = apply(&mut display, &[4, 2]);
    assert_eq!(saved.aid.pending, Some(id));
    let [Effect::SendRecord(payload)] = saved.effects.as_ref() else {
        panic!("a full save did not produce an owned record");
    };
    let restored = apply(&mut display, parse_record(payload.as_slice()).unwrap().data);
    assert_eq!(restored.aid.pending, None);
    assert_eq!(restored.aid.queued_record, None);
    let read = apply(&mut display, &[4, 0x42, 0, 0]);
    assert!(matches!(read.effects.as_ref(), [Effect::SendRecord(_)]));
    assert_eq!(read.aid.queued_record, None);
}

/// Clear drops a pending action without claiming it was released by READ.
#[test]
fn clearing_the_screen_drops_a_pending_aid_without_an_output_record() {
    let mut display = state();
    let clear_read = [4, 0xf3, 0, 4, 0xd9, 0x71];
    let input = build_record(2, &clear_read, RecordOptions::default()).unwrap();
    display.apply_record(&input).unwrap();
    let enter = display.input(InputAction::Aid(AidKey::Enter)).unwrap();
    assert!(enter.queued_aid.is_some());
    let clear = build_record(2, &[4, 0x40], RecordOptions::default()).unwrap();
    let after = display.apply_record(&clear).unwrap();
    assert_eq!(after.aid.pending, None);
    assert_eq!(after.aid.queued_record, None);
    assert!(after.effects.is_empty());
}
