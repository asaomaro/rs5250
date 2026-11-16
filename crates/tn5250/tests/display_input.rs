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
    assert!(!result.applied.effects.is_empty());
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
