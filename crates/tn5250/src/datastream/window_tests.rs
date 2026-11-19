use super::*;
use crate::screen::{
    error::ScreenError,
    window::{Window, WindowLabel, WindowSet},
};

const WINDOW: Window = Window {
    origin: 329,
    width: 20,
    depth: 5,
    cursor_restricted: true,
    pull_down: false,
    border: [0; 10],
    title: None,
    footer: None,
};

fn state(limits: DisplayLimits) -> DisplayState {
    DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        limits,
    )
    .unwrap()
}

#[test]
fn windows_project_flat_bounds_and_label_ranges_without_aliasing_the_frame() {
    let limits = DisplayLimits::default();
    let mut state = state(limits);
    let blank = state.screen(&limits.screen).unwrap();
    assert!(blank.windows().is_empty());
    assert_eq!(blank.active_window(), None);
    let crossing = Window {
        origin: 394,
        cursor_restricted: false,
        title: Some(WindowLabel {
            start: 396,
            length: 2,
        }),
        ..WINDOW
    };
    assert_eq!(crossing.last_cell(state.frame.geometry).unwrap(), 899);
    let zero = Window {
        origin: 0,
        width: 0,
        depth: 0,
        title: None,
        ..crossing
    };
    assert_eq!(zero.last_cell(state.frame.geometry).unwrap(), 85);
    state.frame.windows = WindowSet {
        items: Box::new([crossing, zero]),
        active: Some(0),
    };
    let view = state.screen(&limits.screen).unwrap();
    let snapshot = view.snapshot(&limits.screen).unwrap();
    state.frame.windows = WindowSet::default();
    assert_eq!(view.active_window(), Some(0));
    assert_eq!(snapshot.active_window(), Some(0));
    assert_eq!(snapshot.windows(), &[crossing, zero]);
}

#[test]
fn invalid_window_geometry_label_and_current_index_fail_publication() {
    let limits = DisplayLimits::default();
    let mut state = state(limits);
    for invalid in [
        Window {
            origin: 1900,
            ..WINDOW
        },
        Window {
            title: Some(WindowLabel {
                start: 80,
                length: 2,
            }),
            ..WINDOW
        },
        Window {
            footer: Some(WindowLabel {
                start: 811,
                length: 0,
            }),
            ..WINDOW
        },
    ] {
        state.frame.windows.items = Box::new([invalid]);
        assert!(matches!(
            state.screen(&limits.screen),
            Err(DisplayError::Screen(ScreenError::InvalidPosition))
        ));
    }
    state.frame.windows.items = Box::new([WINDOW]);
    state.frame.windows.active = Some(1);
    assert!(matches!(
        state.screen(&limits.screen),
        Err(DisplayError::Screen(ScreenError::InvalidModel))
    ));
}

#[test]
fn windows_count_toward_retained_candidate_and_projection_storage() {
    let limits = DisplayLimits::default();
    let mut state = state(limits);
    let retained = state.owned_bytes().unwrap();
    state.frame.windows.items = Box::new([WINDOW]);
    let bytes = size_of::<Window>();
    assert_eq!(state.owned_bytes().unwrap(), retained + bytes);
    state.limits.max_retained_bytes = retained + bytes - 1;
    assert!(matches!(
        state.screen(&limits.screen),
        Err(DisplayError::Limit {
            resource: DisplayResource::RetainedBytes,
            ..
        })
    ));
    state.limits = limits;
    state.limits.max_working_bytes = 2 * (retained + bytes) - 1;
    assert!(matches!(
        transaction::Transaction::begin(&state, 0),
        Err(DisplayError::Limit {
            resource: DisplayResource::WorkingBytes,
            ..
        })
    ));
    let projection = size_of::<Screen>()
        + 1920 * (size_of::<crate::screen::model::CellSpec>() + size_of::<bool>());
    state.limits.max_working_bytes = retained + projection + 2 * bytes - 1;
    assert!(matches!(
        state.screen(&limits.screen),
        Err(DisplayError::Limit {
            resource: DisplayResource::WorkingBytes,
            ..
        })
    ));
    state.limits.max_working_bytes += 1;
    assert!(state.screen(&limits.screen).is_ok());
    let mut ledger = Ledger::new(limits, 0).unwrap();
    let snapshot = state.frame.copy_for_sysreq(&limits, &mut ledger).unwrap();
    assert!(snapshot.windows.items.is_empty());
    assert_eq!(
        snapshot.arrays_bytes(&limits).unwrap() + bytes,
        state.frame.arrays_bytes(&limits).unwrap()
    );
}

const CREATE: &[u8] = &[0x80, 0, 0, 5, 20];

fn structured(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x15];
    bytes.extend_from_slice(&u16::try_from(body.len() + 4).unwrap().to_be_bytes());
    bytes.extend_from_slice(&[0xd9, kind]);
    bytes.extend_from_slice(body);
    bytes
}

fn execute(state: &mut DisplayState, body: &[u8]) -> Result<apply::Applied, DisplayError> {
    use crate::protocol::gds::{RecordOptions, build_record};
    state.apply_record(&build_record(2, body, RecordOptions::default()).unwrap())
}

fn order(state: &mut DisplayState, row: u8, col: u8, kind: u8, body: &[u8]) -> apply::Applied {
    let prefix = [4, 0x11, 0, 8, 0x11, row, col];
    execute(state, &[&prefix[..], &structured(kind, body)].concat()).unwrap()
}

#[test]
fn wdsf_windows_follow_creation_containment_and_active_removal() {
    let mut state = state(DisplayLimits::default());
    order(&mut state, 5, 10, 0x51, CREATE);
    let two = order(&mut state, 12, 20, 0x51, &[0xc0, 0, 0, 3, 10]).screen;
    assert_eq!(
        two.windows()
            .iter()
            .map(|window| window.origin)
            .collect::<Vec<_>>(),
        [329, 899]
    );
    assert_eq!(two.active_window(), Some(1));
    assert!(two.windows()[1].pull_down);
    let mismatched = order(&mut state, 12, 20, 0x59, &[0, 0, 0]).screen;
    assert_eq!(mismatched.windows().len(), 2);

    let removed = order(&mut state, 12, 20, 0x59, &[0x40, 0, 0]).screen;
    assert_eq!(removed.windows().len(), 1);
    assert_eq!(removed.active_window(), None);
    let unaffected = order(&mut state, 1, 1, 0x52, &[0, 0]).screen;
    assert!(unaffected.windows()[0].cursor_restricted);

    let narrower = order(&mut state, 5, 10, 0x51, &[0x80, 0, 0, 4, 8]).screen;
    assert_eq!(
        narrower
            .windows()
            .iter()
            .map(|window| window.width)
            .collect::<Vec<_>>(),
        [20, 8]
    );
    let replaced = order(&mut state, 5, 10, 0x51, CREATE).screen;
    assert_eq!(replaced.windows().len(), 1);
    let unrestricted = order(&mut state, 1, 1, 0x52, &[0, 0]).screen;
    assert_eq!(unrestricted.active_window(), Some(0));
    assert!(!unrestricted.windows()[0].cursor_restricted);
}

#[test]
fn window_minors_preserve_defaults_and_calculate_label_extents() {
    let mut state = state(DisplayLimits::default());
    let minors: &[u8] = &[
        5, 1, 0x80, 0, 0x38, 8, 0x10, 0x80, 0, 0, 0, 0xc1, 0xc2, 8, 0x10, 0x20, 0, 0x27, 0, 0xc1,
        0xc2, 2, 0x7e,
    ];
    let view = order(&mut state, 5, 10, 0x51, &[CREATE, minors].concat()).screen;
    let window = &view.windows()[0];
    assert_eq!(window.border[..3], [0x38, 3147, 4939]);
    assert_eq!(
        window.title,
        Some(WindowLabel {
            start: 331,
            length: 2
        })
    );
    assert_eq!(
        window.footer,
        Some(WindowLabel {
            start: 821,
            length: 2
        })
    );
    let zero = order(&mut state, 6, 20, 0x51, &[0x80, 0, 0, 0, 0]).screen;
    assert_eq!((zero.windows()[1].width, zero.windows()[1].depth), (0, 0));
}

#[test]
fn windows_survive_soh_and_retire_on_explicit_gui_and_unit_clear() {
    let mut state = state(DisplayLimits::default());
    state.config.alternate = ScreenSize::Size27x132;
    for clear in [&[4, 0x50][..], &[4, 0x40], &[4, 0x20, 0]] {
        order(&mut state, 5, 10, 0x51, CREATE);
        let soh = execute(&mut state, &[4, 0x11, 0, 0, 1, 1, 0]).unwrap();
        assert_eq!(soh.screen.windows().len(), 1);
        let view = execute(&mut state, clear).unwrap().screen;
        assert!(view.windows().is_empty());
        assert_eq!(view.active_window(), None);
    }
    order(&mut state, 5, 10, 0x51, CREATE);
    let view = order(&mut state, 1, 1, 0x5f, &[0, 0, 0]).screen;
    assert!(view.windows().is_empty());
}

fn assert_sense(applied: &apply::Applied, expected: u32) {
    use super::effects::Effect;
    use crate::protocol::gds::build_negative_response;
    let mut replies = applied.effects.iter().filter_map(|effect| match effect {
        Effect::SendRecord(bytes) => Some(bytes.as_slice()),
        _ => None,
    });
    assert_eq!(
        replies.next(),
        Some(build_negative_response(expected).unwrap().as_slice())
    );
    assert_eq!(replies.next(), None);
}

#[test]
fn window_sense_completes_the_valid_prefix_and_does_not_execute_the_suffix() {
    let mut state = state(DisplayLimits::default());
    order(&mut state, 5, 10, 0x51, CREATE);
    for (row, col, kind, body, expected) in [
        (1, 2, 0x52, &[0, 0, 0][..], 0x1005_0110),
        (1, 2, 0x51, &[0, 0, 0, 5][..], 0x1005_0113),
        (24, 79, 0x51, CREATE, 0x1005_0112),
        (1, 2, 0x59, &[0, 0][..], 0x1005_0110),
        (1, 2, 0x51, &[0x80, 0, 0, 5, 20, 0][..], 0x1005_0113),
        (1, 2, 0x5f, &[0, 0][..], 0x1005_0110),
        (1, 2, 0x5f, &[0, 0, 0, 0][..], 0x1005_0110),
    ] {
        let prefix = [4, 0x11, 0, 0, 0x11, 1, 2, 0xc1, 0x11, row, col];
        let suffix = [0x11, 1, 3, 0xc2, 4, 0x40];
        let record = [&prefix[..], &structured(kind, body), &suffix].concat();
        let applied = execute(&mut state, &record).unwrap();
        assert_sense(&applied, expected);
        assert_eq!(state.frame.cells[1].host, 0xc1);
        assert_eq!(state.frame.cells[2].host, 0);
        assert!(applied.screen.windows()[0].cursor_restricted);
        assert!(state.pending.is_none());
    }
    let accepted = order(&mut state, 1, 1, 0x52, &[0, 0]);
    assert!(!accepted.screen.windows()[0].cursor_restricted);
}

#[test]
fn resumed_wtd_flushes_window_sense_once_and_drops_the_trailing_tape() {
    let mut state = state(DisplayLimits::default());
    order(&mut state, 5, 10, 0x51, CREATE);
    let tape = [
        &[4, 0x21, 0xf0, 4, 0x11, 0, 0, 0x11, 1, 2, 0xc1][..],
        &structured(0x52, &[0, 0, 0]),
        &[4, 0x40],
    ]
    .concat();
    let waiting = execute(&mut state, &tape).unwrap();
    assert_eq!(waiting.progress, apply::Progress::AwaitingMessageAck);
    let resumed = state.acknowledge_message().unwrap();
    assert_eq!(resumed.progress, apply::Progress::Complete);
    assert_sense(&resumed, 0x1005_0110);
    assert!(resumed.screen.windows()[0].cursor_restricted);
    assert_eq!(state.frame.cells[1].host, 0xc1);
    assert!(state.pending.is_none());
}

#[test]
fn clearing_the_live_window_during_sysreq_is_not_undone_on_exit() {
    use crate::{aid_keys::AidKey, datastream::input::InputAction};
    let mut state = state(DisplayLimits::default());
    for clear in [0x50, 0x40] {
        order(&mut state, 5, 10, 0x51, CREATE);
        let opened = state.input(InputAction::Aid(AidKey::SysReq)).unwrap();
        assert_eq!(opened.applied.screen.windows().len(), 1);
        let applied = execute(&mut state, &[4, clear]).unwrap();
        assert!(applied.screen.windows().is_empty());
        assert_eq!(applied.status.sysreq, clear == 0x50);
        if applied.status.sysreq {
            let closed = state.input(InputAction::Aid(AidKey::Attn)).unwrap();
            assert!(!closed.applied.status.sysreq);
            assert!(closed.applied.screen.windows().is_empty());
        }
    }
}

#[test]
fn a_window_that_exceeds_retained_budget_does_not_replace_current_state() {
    let mut state = state(DisplayLimits::default());
    order(&mut state, 5, 10, 0x51, CREATE);
    let old = state.frame.windows.items[0];
    let occupied = state.owned_bytes().unwrap();
    state.limits.max_retained_bytes = occupied;
    let record = [
        &[4, 0x11, 0, 0, 0x11, 12, 20][..],
        &structured(0x51, CREATE),
    ]
    .concat();
    assert!(matches!(
        execute(&mut state, &record),
        Err(DisplayError::Limit {
            resource: DisplayResource::RetainedBytes,
            ..
        })
    ));
    assert_eq!(state.frame.windows.items.as_ref(), &[old]);
    assert_eq!(state.frame.windows.active, Some(0));
    assert_eq!(state.owned_bytes().unwrap(), occupied);
}

#[test]
fn window_border_and_labels_reach_the_physical_and_masked_public_planes() {
    use crate::screen::model::PublicContent;
    let limits = DisplayLimits::default();
    for ccsid in [37, 939] {
        let mut state = state(limits);
        state.config.ccsid = ccsid;
        execute(
            &mut state,
            &[4, 0x40, 4, 0x11, 0, 0, 0x11, 6, 13, 0xe7, 0x11, 6, 50, 0xe8],
        )
        .unwrap();
        let labels: &[u8] = &[
            8, 0x10, 0x80, 0, 0, 0, 0xc1, 0xc2, 8, 0x10, 0x20, 0, 0x27, 0, 0xc1, 0xc2,
        ];
        let window = order(&mut state, 5, 10, 0x51, &[CREATE, labels].concat());
        let screen = window.screen.snapshot(&limits.screen).unwrap();
        assert_eq!(state.frame.controls.write_address, 329);
        for (index, expected) in [
            (329, 58),
            (330, 75),
            (331, 193),
            (332, 194),
            (409, 58),
            (410, 122),
            (411, 32),
            (412, 0),
            (434, 32),
            (809, 58),
            (810, 122),
            (820, 39),
            (821, 193),
            (822, 194),
            (823, 58),
        ] {
            assert_eq!(
                state.frame.cells[index].host, expected,
                "CCSID {ccsid}, cell {index}"
            );
        }
        let public = |index: usize| screen.cells()[index].content;
        assert!(matches!(public(330), PublicContent::Glyph { ch: '.', .. }));
        assert!(matches!(public(331), PublicContent::Glyph { ch: 'A', .. }));
        assert!(matches!(public(410), PublicContent::Glyph { ch: ':', .. }));
        assert!(matches!(public(449), PublicContent::Glyph { ch: 'Y', .. }));
        assert_eq!(public(821), PublicContent::Blank);
        assert_eq!(public(822), PublicContent::Blank);
        assert_eq!(screen.windows()[0].border[1], 3147);
    }
}

#[test]
fn hidden_border_glyphs_stay_private_after_network_save_and_restore() {
    use crate::screen::model::PublicContent;

    let limits = DisplayLimits::default();
    for ccsid in [37, 939] {
        for attr in [0x27, 0x2f, 0x37, 0x3f] {
            let mut state = state(limits);
            state.config.ccsid = ccsid;
            let minor = [
                13, 1, 0x80, 0, attr, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8,
            ];
            let original = order(&mut state, 5, 10, 0x51, &[CREATE, &minor].concat());
            let wanted = [u16::from(attr), 32, 32, 32, 32, 32, 32, 32, 32, 32];
            let check = |view: &crate::screen::model::Screen| {
                assert_eq!(
                    view.windows()[0].border,
                    wanted,
                    "CCSID {ccsid}, attr {attr:#x}"
                );
                assert!(!format!("{:?}", view.windows()[0]).contains("193"));
                let screen = view.snapshot(&limits.screen).unwrap();
                assert_eq!(screen.windows()[0].border, wanted);
                assert_eq!(screen.cells()[330].content, PublicContent::Attribute);
            };
            check(&original.screen);
            assert_eq!(
                state.frame.windows.items[0].border[1..9],
                [193, 194, 195, 196, 197, 198, 199, 200]
            );

            let saved = save_response(&mut state, &[4, 2]);
            execute(&mut state, &[4, 0x40]).unwrap();
            let restored = execute(&mut state, &saved).unwrap();
            check(&restored.screen);
            assert_eq!(
                state.frame.windows.items[0].border[1..9],
                [193, 194, 195, 196, 197, 198, 199, 200]
            );
        }
    }
}

#[test]
fn window_painting_erases_only_grid_cells_in_its_flat_extent() {
    use crate::screen::grid::GridDirection;
    let limits = DisplayLimits::default();
    let mut state = state(limits);
    let grid = [
        1, 0x20, 0, 0x20, 0, 4, 8, 7, 0, 0, 6, 15, 2, 0, 7, 0, 0, 12, 15, 2, 0,
    ];
    let record = [&[4, 0x11, 0, 0][..], &structured(0x60, &grid)].concat();
    execute(&mut state, &record).unwrap();
    let inside = state.frame.geometry.position(5, 14).unwrap();
    let outside = state.frame.geometry.position(11, 14).unwrap();
    assert!(
        state.frame.grid.cells()[inside]
            .stroke(GridDirection::Top)
            .is_some()
    );
    let w = order(&mut state, 5, 10, 0x51, CREATE);
    assert!(w.screen.grid()[inside].stroke(GridDirection::Top).is_none());
    assert!(
        w.screen.grid()[outside]
            .stroke(GridDirection::Top)
            .is_some()
    );
    assert!(
        state.frame.grid.cells()[inside]
            .stroke(GridDirection::Top)
            .is_none()
    );
    let removed = order(&mut state, 5, 10, 0x59, &[0, 0, 0]).screen;
    assert!(removed.windows().is_empty());
    assert_eq!(state.frame.cells[330].host, 75);
    assert!(removed.grid()[inside].stroke(GridDirection::Top).is_none());
    assert!(removed.grid()[outside].stroke(GridDirection::Top).is_some());
}

#[test]
fn window_frame_crosses_the_right_edge_at_its_flat_physical_positions() {
    let mut state = state(DisplayLimits::default());
    let drawn = order(&mut state, 5, 75, 0x51, CREATE);
    assert_eq!(drawn.screen.windows()[0].origin, 394);
    assert_eq!(state.frame.cells[394].host, 58);
    assert_eq!(state.frame.cells[395].host, 75);
    assert_eq!(state.frame.cells[400].host, 75);
    assert_eq!(state.frame.cells[418].host, 75);
    assert_eq!(state.frame.cells[419].host, 32);
}

#[test]
fn removing_a_window_preserves_the_current_border_and_label_cells() {
    let limits = DisplayLimits::default();
    for (kind, body) in [(0x59, [0, 0, 0]), (0x5f, [0, 0, 0]), (0x5f, [0x80, 0, 0])] {
        let mut state = state(limits);
        let label = [8, 0x10, 0x80, 0, 0, 0, 0xc1, 0xc2];
        order(&mut state, 5, 10, 0x51, &[CREATE, &label].concat());
        execute(
            &mut state,
            &[
                4, 0x11, 0, 0, 0x11, 5, 11, 0xc4, 0xc3, 0xc2, 0x11, 6, 13, 0xe7,
            ],
        )
        .unwrap();
        let indices = [330, 331, 332, 412, 434];
        let host = |state: &DisplayState| indices.map(|at| state.frame.cells[at].host);
        let before = host(&state);
        assert_eq!(&before[..4], &[196, 195, 194, 231]);
        let cleared = order(&mut state, 5, 10, kind, &body);
        assert!(cleared.screen.windows().is_empty());
        assert_eq!(host(&state), before);
    }
}

#[test]
fn window_navigation_matches_the_right_edge_crossover_observations() {
    use crate::datastream::input::{InputAction, InputKey};
    // ACS F12. Each row contains the starting cell and its independent Up/Down/Left/Right results.
    let cases = [
        (476, [396, 556, 475, 477]),
        (477, [877, 557, 816, 478]),
        (478, [878, 558, 477, 479]),
        (479, [879, 559, 478, 557]),
        (480, [400, 560, 479, 481]),
        (556, [476, 636, 555, 557]),
        (557, [477, 637, 416, 558]),
        (559, [479, 639, 558, 637]),
        (797, [717, 477, 656, 798]),
        (799, [719, 479, 798, 877]),
        (816, [736, 896, 815, 817]),
        (877, [797, 957, 876, 878]),
    ];
    let keys = [
        InputKey::Up,
        InputKey::Down,
        InputKey::Left,
        InputKey::Right,
    ];
    let limits = DisplayLimits::default();
    for ccsid in [37, 939] {
        let mut state = state(limits);
        state.config.ccsid = ccsid;
        order(&mut state, 5, 75, 0x51, CREATE);
        for (start, targets) in cases {
            for (key, expected) in keys.into_iter().zip(targets) {
                state
                    .input(InputAction::MoveTo {
                        row: start / 80,
                        column: start % 80,
                    })
                    .unwrap();
                assert_eq!(state.frame.controls.cursor, start);
                state.input(InputAction::Key(key)).unwrap();
                assert_eq!(
                    state.frame.controls.cursor, expected,
                    "CCSID {ccsid}, {start}, {key:?}"
                );
            }
        }
    }
}

#[test]
fn only_the_active_restricted_window_changes_arrow_destinations() {
    use crate::datastream::input::{InputAction, InputKey};
    let limits = DisplayLimits::default();
    let keys = |state: &mut DisplayState, expected: [usize; 5]| {
        let movement = state
            .input(InputAction::MoveTo { row: 6, column: 13 })
            .unwrap();
        assert_eq!(movement.applied.status.cursor, 493);
        for position in expected {
            state.input(InputAction::Key(InputKey::Up)).unwrap();
            assert_eq!(state.frame.controls.cursor, position);
        }
    };
    for ccsid in [37, 939] {
        let mut state = state(limits);
        state.config.ccsid = ccsid;
        order(&mut state, 5, 10, 0x51, CREATE);
        keys(&mut state, [413, 733, 653, 573, 493]);

        order(&mut state, 5, 10, 0x52, &[0, 0]);
        keys(&mut state, [413, 333, 253, 173, 93]);

        order(&mut state, 5, 10, 0x51, CREATE);
        order(&mut state, 12, 20, 0x51, CREATE);
        order(&mut state, 12, 20, 0x59, &[0, 0, 0]);
        assert_eq!(state.frame.windows.active, None);
        assert!(state.frame.windows.items[0].cursor_restricted);
        keys(&mut state, [413, 333, 253, 173, 93]);
    }
}

fn save_response(state: &mut DisplayState, command: &[u8]) -> Vec<u8> {
    use super::effects::Effect;
    use crate::protocol::gds::parse_record;
    let saved = execute(state, command).unwrap();
    saved
        .effects
        .iter()
        .find_map(|effect| match effect {
            Effect::SendRecord(bytes) => {
                Some(parse_record(bytes.as_slice()).unwrap().data.to_vec())
            }
            _ => None,
        })
        .unwrap()
}

#[test]
fn full_window_snapshot_recovers_its_geometry_grid_and_unrestricted_reference() {
    use crate::screen::grid::GridDirection;
    let limits = DisplayLimits::default();
    let mut state = state(limits);
    state.config.alternate = ScreenSize::Size27x132;
    order(&mut state, 5, 10, 0x51, CREATE);
    order(&mut state, 1, 1, 0x52, &[0, 0]);
    let grid = [1, 0x20, 0, 0x20, 0, 4, 8, 7, 0, 0, 1, 15, 2, 0];
    let orders = [&[4, 0x11, 0, 0][..], &structured(0x60, &grid)].concat();
    let base = execute(&mut state, &orders)
        .unwrap()
        .screen
        .snapshot(&limits.screen)
        .unwrap();
    let save = save_response(&mut state, &[4, 2]);
    assert_eq!(save[32] & 0x80, 0);
    assert_eq!(save[33] & 0xa0, 0xa0);
    let alternate = execute(&mut state, &[4, 0x20, 0]).unwrap();
    assert_eq!(alternate.screen.geometry().cols(), 132);
    order(&mut state, 13, 10, 0x51, CREATE);

    let restored = execute(&mut state, &save)
        .unwrap()
        .screen
        .snapshot(&limits.screen)
        .unwrap();
    assert_eq!(base.geometry(), restored.geometry());
    assert_eq!(base.cells(), restored.cells());
    assert_eq!(base.windows(), restored.windows());
    assert_eq!(restored.active_window(), Some(0));
    assert!(!restored.windows()[0].cursor_restricted);
    assert_eq!(base.grid(), restored.grid());
    assert!(restored.grid()[14].stroke(GridDirection::Top).is_some());
}

#[test]
fn partial_snapshot_restores_all_windows_and_applies_normal_label_text_bounds() {
    use crate::screen::model::PublicContent;
    let limits = DisplayLimits::default();
    let mut state = state(limits);
    let label = [8, 0x10, 0x80, 0, 0, 0, 0xc1, 0xc2];
    order(&mut state, 5, 10, 0x51, &[CREATE, &label].concat());
    order(&mut state, 12, 10, 0x51, CREATE);
    order(&mut state, 12, 10, 0x59, &[0, 0, 0]);
    let original = state.frame.windows.items[0];
    assert_eq!(state.frame.windows.active, None);
    let partial = save_response(&mut state, &[4, 3, 1, 1, 0, 1, 5]);
    assert_eq!(&partial[..6], &[4, 0x13, 0, 0, 4, 0x13]);
    order(&mut state, 1, 1, 0x5f, &[0, 0, 0]);
    execute(&mut state, &[4, 0x11, 0, 0, 0x11, 5, 12, 0xc3]).unwrap();
    assert_eq!(state.frame.cells[331].host, 0xc3);

    let restored = execute(&mut state, &partial)
        .unwrap()
        .screen
        .snapshot(&limits.screen)
        .unwrap();
    assert_eq!(restored.windows(), &[original]);
    assert_eq!(restored.active_window(), None);
    assert!(matches!(
        restored.cells()[331].content,
        PublicContent::Glyph { ch: 'C', .. }
    ));
}

#[test]
fn inner_local_snapshots_keep_the_network_window_lifetime() {
    use crate::aid_keys::AidKey;
    use crate::datastream::input::{InputAction, InputKey};
    let mut state = state(DisplayLimits::default());
    let blank = save_response(&mut state, &[4, 2]);
    order(&mut state, 5, 10, 0x51, CREATE);
    let window = save_response(&mut state, &[4, 2]);

    let opened = state.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    assert_eq!(opened.applied.screen.windows().len(), 1);
    let replaced = execute(&mut state, &blank).unwrap();
    assert!(replaced.status.sysreq);
    assert!(replaced.screen.windows().is_empty());
    let closed = state.input(InputAction::Key(InputKey::Reset)).unwrap();
    assert!(!closed.applied.status.sysreq);
    assert!(closed.applied.screen.windows().is_empty());

    execute(&mut state, &[4, 0x21, 0xf0]).unwrap();
    let restored = execute(&mut state, &window).unwrap();
    assert!(restored.screen.windows()[0].cursor_restricted);
    assert_eq!(restored.screen.active_window(), Some(0));
    let acknowledged = state.acknowledge_message().unwrap();
    assert_eq!(acknowledged.screen.windows(), restored.screen.windows());
}

#[test]
fn malformed_native_window_tails_do_not_publish_earlier_orders() {
    let mut state = state(DisplayLimits::default());
    order(&mut state, 5, 10, 0x51, CREATE);
    let expected = state.frame.windows.items.clone();
    let save = save_response(&mut state, &[4, 2]);
    let tail = save.len() - 37;
    for (offset, byte) in [
        (tail + 1, 0),    // zero count with a declared tail
        (tail + 3, 1),    // current index outside the list
        (tail + 4, 0xff), // origin outside the decoded geometry
        (tail + 8, 0x81), // reserved flag
        (tail + 32, 1),   // absent label with a nonzero length
    ] {
        let mut malformed = save.clone();
        malformed[offset] = byte;
        let record = [&[4, 0x11, 0, 0, 0xc2][..], &malformed].concat();
        assert!(
            matches!(
                execute(&mut state, &record),
                Err(DisplayError::InvalidSavedPayload)
            ),
            "offset {offset}"
        );
        assert_eq!(state.frame.cells[0].host, 0);
        assert_eq!(state.frame.windows.items, expected);
        assert_eq!(state.frame.windows.active, Some(0));
    }
    assert!(matches!(
        execute(&mut state, &save[..save.len() - 1]),
        Err(DisplayError::InvalidSavedPayload)
    ));
}

#[test]
fn a_window_tail_can_exhaust_saved_and_retained_budgets_atomically() {
    let mut state = state(DisplayLimits::default());
    order(&mut state, 5, 10, 0x51, CREATE);
    order(&mut state, 12, 10, 0x51, CREATE);
    let save = save_response(&mut state, &[4, 2]);
    order(&mut state, 12, 10, 0x59, &[0, 0, 0]);
    let base = state.owned_bytes().unwrap();
    state.limits.max_retained_bytes = base;
    assert!(matches!(
        execute(&mut state, &save),
        Err(DisplayError::Limit {
            resource: DisplayResource::RetainedBytes,
            ..
        })
    ));
    assert_eq!(state.frame.windows.items.len(), 1);
    assert_eq!(state.frame.windows.active, None);
    state.limits.max_retained_bytes = DisplayLimits::default().max_retained_bytes;
    state.limits.max_saved_bytes = save.len() - 3;
    assert!(matches!(
        execute(&mut state, &save),
        Err(DisplayError::Limit {
            resource: DisplayResource::SavedBytes,
            ..
        })
    ));
    assert_eq!(state.owned_bytes().unwrap(), base);
}
