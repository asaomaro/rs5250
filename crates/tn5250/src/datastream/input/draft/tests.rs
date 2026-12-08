//! Native draft transactions use synthetic records and private-state assertions only.
use super::*;
use crate::{
    datastream::{DisplayConfig, limits::DisplayLimits},
    protocol::{
        constants::ffw,
        gds::{RecordOptions, build_record},
    },
    screen::limits::ScreenLimits,
    terminal_type::ScreenSize,
};

/// Two declared fields and a pending READ make both atomic edits and actual replies observable.
fn display(first: u16, second: u16, hidden: bool) -> DisplayState {
    let mut state = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    let mut body = vec![4, 64, 4, 17, 0, 8];
    for (column, flags, attr) in [
        (2, first, if hidden { 0x27 } else { 0x20 }),
        (8, second, 0x20),
    ] {
        body.extend([
            17,
            1,
            column,
            29,
            (flags >> 8) as u8,
            flags as u8,
            attr,
            0,
            4,
        ]);
    }
    body.extend([19, 1, 3, 4, 0x42, 0, 0]);
    state
        .apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
        .unwrap();
    state
}

fn field(start: usize, edits: &[(usize, DraftValue)]) -> FieldDraft {
    FieldDraft {
        start,
        length: 4,
        edits: edits
            .iter()
            .map(|&(offset, value)| DraftEdit { offset, value })
            .collect(),
        completion: None,
    }
}
fn request(fields: Vec<FieldDraft>) -> Draft {
    Draft {
        fields,
        cursor: 2,
        aid: AidKey::Enter,
    }
}

#[test]
fn multiple_fields_have_one_reply_and_no_midway_auto_enter() {
    let mut state = display(0x4000 | ffw::AUTO_ENTER, 0x4000, false);
    let mut draft = request(vec![
        field(
            2,
            &[
                (0, DraftValue::Character('A')),
                (1, DraftValue::Character('B')),
                (2, DraftValue::Character('C')),
                (3, DraftValue::Character('D')),
            ],
        ),
        field(8, &[(0, DraftValue::Character('Z'))]),
    ]);
    draft.cursor = 8;
    let result = state.commit_draft(&draft).unwrap();
    assert_eq!(result.outcome, InputOutcome::Accepted);
    assert_eq!(result.applied.effects.len(), 1);
    assert_eq!(result.applied.aid.input_record, Some(0));
    let Effect::SendRecord(record) = &result.applied.effects[0] else {
        panic!("expected reply")
    };
    assert!(
        record
            .as_slice()
            .windows(4)
            .any(|bytes| bytes == [0xc1, 0xc2, 0xc3, 0xc4])
    );
    assert!(record.as_slice().contains(&0xe9));
    assert!(state.input_status().locked);
}

#[test]
fn later_bad_field_rolls_back_earlier_edits_and_sends_nothing() {
    for second in [
        field(8, &[(0, DraftValue::Character('A'))]),
        field(8, &[(4, DraftValue::Null)]),
        field(2, &[(1, DraftValue::Null)]),
    ] {
        let mut state = display(0x4000, 0x4000 | ffw::SHIFT_DIGITS_ONLY, false);
        let before = state.input_status();
        assert!(
            state
                .commit_draft(&request(vec![
                    field(2, &[(0, DraftValue::Character('Q'))]),
                    second
                ]))
                .is_err()
        );
        assert_eq!(state.input_status(), before);
        assert_eq!(state.frame.cells[2].host, 0);
        assert!(!state.frame.fields[0].spec.ffw.modified());
    }
}

#[test]
fn masked_retention_uses_the_base_field_without_disclosing_it() {
    let mut state = display(0x4000, 0x4000, true);
    state
        .input(super::super::InputAction::Character('S'))
        .unwrap();
    state
        .input(super::super::InputAction::Character('E'))
        .unwrap();
    let draft = request(vec![field(
        2,
        &[
            (0, DraftValue::Character('X')),
            (
                1,
                DraftValue::Retain {
                    source: 0,
                    length: 2,
                },
            ),
        ],
    )]);
    let result = state.commit_draft(&draft).unwrap();
    assert_eq!(result.outcome, InputOutcome::Accepted);
    assert_eq!(
        (
            state.frame.cells[2].host,
            state.frame.cells[3].host,
            state.frame.cells[4].host
        ),
        (0xe7, 0xe2, 0xc5)
    );
    let text = result
        .applied
        .screen
        .text(&ScreenLimits::default())
        .unwrap();
    assert!(!text.contains('X') && !text.contains('S') && !text.contains('E'));
    for value in [
        format!("{draft:?}"),
        format!("{:?}", draft.fields[0]),
        format!("{:?}", DraftValue::Character('秘')),
    ] {
        assert!(!value.contains('秘') && !value.contains('X'));
    }
}

#[test]
fn bypass_overlap_foreign_retention_and_complex_fields_are_rejected() {
    for edits in [
        vec![(
            0,
            DraftValue::Retain {
                source: 3,
                length: 2,
            },
        )],
        vec![(0, DraftValue::Null), (0, DraftValue::Null)],
    ] {
        let mut state = display(0x4000, 0x4000, false);
        assert!(
            state
                .commit_draft(&request(vec![field(2, &edits)]))
                .is_err()
        );
    }
    let mut state = display(0x4000 | ffw::BYPASS, 0x4000, false);
    assert!(
        state
            .commit_draft(&request(vec![field(2, &[(0, DraftValue::Null)])]))
            .is_err()
    );
    let mut state = display(0x4000, 0x4000, false);
    state.frame.fields[0].spec.dbcs = DbcsType::Open;
    assert!(matches!(
        state.commit_draft(&request(vec![field(2, &[])])),
        Err(DisplayError::UnsupportedFeature(_))
    ));
}

#[test]
fn aid_domain_rejection_keeps_valid_edits_without_input_record() {
    let mut state = display(0x4000 | ffw::ADJUST_MANDATORY_FILL, 0x4000, false);
    let result = state
        .commit_draft(&request(vec![field(2, &[(0, DraftValue::Character('A'))])]))
        .unwrap();
    assert_eq!(
        result.outcome,
        InputOutcome::Rejected(InputRejection::Operator(20))
    );
    assert_eq!(result.applied.aid.input_record, None);
    assert_eq!(state.frame.cells[2].host, 0xc1);
    assert!(state.input_status().awaiting_help);
}

#[test]
fn final_cursor_cannot_skip_an_edited_fields_mandatory_or_modulus_gate() {
    for checksum in [false, true] {
        let mut state = display(
            0x4000
                | if checksum {
                    0
                } else {
                    ffw::ADJUST_MANDATORY_FILL
                },
            0x4000,
            false,
        );
        if checksum {
            state.frame.fields[0].spec.self_check = Some(crate::screen::field::SelfCheck::Mod10);
        }
        let edits = if checksum {
            vec![
                (0, DraftValue::Character('1')),
                (1, DraftValue::Character('2')),
                (2, DraftValue::Character('6')),
                (3, DraftValue::Character('9')),
            ]
        } else {
            vec![(0, DraftValue::Character('A'))]
        };
        let mut draft = request(vec![
            field(2, &edits),
            field(8, &[(0, DraftValue::Character('Z'))]),
        ]);
        draft.cursor = 8;
        let result = state.commit_draft(&draft).unwrap();
        assert_eq!(
            result.outcome,
            InputOutcome::Rejected(InputRejection::Operator(if checksum { 21 } else { 20 }))
        );
        assert_eq!(result.applied.aid.input_record, None);
        assert_eq!(state.input_status().cursor, 2);
        assert_eq!(state.frame.cells[8].host, 0xe9);
    }
}

#[test]
fn request_budget_failure_keeps_the_entire_state() {
    let mut state = display(0x4000, 0x4000, false);
    state.limits.max_commands = 2;
    let before = state.input_status();
    let result = state.commit_draft(&request(vec![field(
        2,
        &[
            (0, DraftValue::Character('A')),
            (1, DraftValue::Character('B')),
        ],
    )]));
    assert!(matches!(
        result,
        Err(DisplayError::Limit {
            resource: R::Commands,
            ..
        })
    ));
    assert_eq!(state.input_status(), before);
    assert_eq!(state.frame.cells[2].host, 0);
}

#[test]
fn completion_is_validated_natively_and_cannot_waive_another_fields_exit() {
    let mut state = display(0x4000 | ffw::ADJUST_RIGHT_ZERO, 0x4000, false);
    let mut first = field(
        2,
        &[
            (0, DraftValue::Character('1')),
            (1, DraftValue::Character('2')),
        ],
    );
    first.completion = Some(Completion {
        offset: 2,
        key: CompletionKey::Exit,
    });
    let result = state.commit_draft(&request(vec![first])).unwrap();
    assert_eq!(result.outcome, InputOutcome::Accepted);
    assert_eq!(
        state.frame.cells[2..6]
            .iter()
            .map(|c| c.host)
            .collect::<Vec<_>>(),
        [0xf0, 0xf0, 0xf1, 0xf2]
    );

    let mut state = display(0x4000, 0x4000 | ffw::ADJUST_RIGHT_ZERO, false);
    let mut first = field(2, &[(0, DraftValue::Character('A'))]);
    first.completion = Some(Completion {
        offset: 1,
        key: CompletionKey::Exit,
    });
    let mut draft = request(vec![first, field(8, &[(0, DraftValue::Character('1'))])]);
    draft.cursor = 8;
    let result = state.commit_draft(&draft).unwrap();
    assert_eq!(
        result.outcome,
        InputOutcome::Rejected(InputRejection::Operator(32))
    );
    assert_eq!(result.applied.aid.input_record, None);
}

#[test]
fn locked_flag_keys_do_not_accept_a_hidden_edit_batch() {
    let mut state = display(0x4000, 0x4000, false);
    state.frame.controls.keyboard_locked = true;
    let mut draft = request(vec![field(2, &[(0, DraftValue::Character('A'))])]);
    draft.aid = AidKey::Attn;
    assert!(matches!(
        state.commit_draft(&draft),
        Err(DisplayError::InvalidField { .. })
    ));
    assert_eq!(state.frame.cells[2].host, 0);
    draft.fields.clear();
    let result = state.commit_draft(&draft).unwrap();
    assert_eq!(result.outcome, InputOutcome::Accepted);
    assert_eq!(result.applied.effects.len(), 1);
}

#[test]
fn overlapping_hidden_declaration_cannot_be_moved_into_a_visible_cell() {
    let mut state = display(0x4000, 0x4000, false);
    state
        .input(super::super::InputAction::Character('S'))
        .unwrap();
    state
        .input(super::super::InputAction::Character('E'))
        .unwrap();
    let mut hidden = state.frame.fields[1];
    hidden.spec.start = 3;
    hidden.spec.len = 2;
    hidden.spec.input_len = 2;
    hidden.spec.attribute = crate::screen::attributes::DisplayAttribute::new(0x27).unwrap();
    state.aux.host = crate::datastream::transaction::HostFormat::Detached(
        crate::datastream::frame::FormatTable {
            fields: vec![hidden].into_boxed_slice(),
            continuation_orphaned: false,
            navigation: state.frame.navigation,
            cursor_move_input: false,
        },
    );
    let result = state.commit_draft(&request(vec![field(
        2,
        &[(
            0,
            DraftValue::Retain {
                source: 1,
                length: 1,
            },
        )],
    )]));
    assert!(
        matches!(result, Err(DisplayError::InvalidField { .. })),
        "{:?}",
        result.map(|_| ())
    );
    assert_eq!(state.frame.cells[2].host, 0xe2);
    assert!(!state.input_status().locked);
}
