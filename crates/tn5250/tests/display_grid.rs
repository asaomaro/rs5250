//! Independent ACS grid observations are compared with the native public screen, not its candidate storage.

use ts5250_tn5250::{
    aid_keys::AidKey,
    datastream::{
        DisplayConfig, DisplayState,
        effects::Effect,
        input::{InputAction, InputKey},
        limits::DisplayLimits,
    },
    protocol::gds::{RecordOptions, build_record, parse_record},
    screen::{
        grid::{GridDirection, GridStroke},
        limits::ScreenLimits,
        model::{PublicContent, PublicScreen},
    },
    terminal_type::ScreenSize,
};

// Source: 20261119-native-tn5250-grid F3/F4, fixed ACS-style synthetic 40x8 rectangle.
const ACS_BOX: &[u8] = &[
    4, 0x11, 0, 0, 0x15, 0, 0x16, 0xd9, 0x60, 1, 0x20, 0, 0x20, 0, 4, 0, 11, 4, 0, 5, 5, 40, 8,
    0xff, 0xff, 0xff, 0xff,
];
const CLEAR_UNIT: &[u8] = &[4, 0x40];
const CLEAR_ALTERNATE: &[u8] = &[4, 0x20, 0];
const REMOVE_GUI: &[u8] = &[4, 0x11, 0, 0, 0x15, 0, 7, 0xd9, 0x5f, 0, 0, 0];
const STROKE_ONE: GridStroke = GridStroke {
    color: 4,
    line_style: 8,
};
const STROKE_TWO: GridStroke = GridStroke {
    color: 2,
    line_style: 3,
};

fn initial(ccsid: u32, alternate: ScreenSize) -> DisplayState {
    DisplayState::new(DisplayConfig { ccsid, alternate }, DisplayLimits::default()).unwrap()
}

fn run(state: &mut DisplayState, bytes: &[u8]) -> PublicScreen {
    let record = build_record(2, bytes, RecordOptions::default()).unwrap();
    state
        .apply_record(&record)
        .unwrap()
        .screen
        .snapshot(&ScreenLimits::default())
        .unwrap()
}

fn erase_rectangle(row: u8, col: u8, width: u8, height: u8) -> [u8; 16] {
    [
        4, 0x11, 0, 0, 0x15, 0, 11, 0xd9, 0x61, 1, 0, 0, row, col, width, height,
    ]
}

/// Project independently recorded GridPlane bits to the source's top/left convention for comparison.
fn visible_metrics(view: &PublicScreen) -> (usize, i32) {
    let geometry = view.geometry();
    let mut plane = vec![0i32; geometry.len()];
    for (index, cell) in view.grid().iter().enumerate() {
        use GridDirection::*;
        for direction in [Top, Bottom, Left, Right] {
            if cell.anchored_stroke(direction).is_some() {
                plane[index] |= match direction {
                    Top => 4,
                    Bottom => 1,
                    Left => 8,
                    Right => 2,
                };
            }
            if cell.stroke(direction).is_none() {
                continue;
            }
            let (target, bit) = match direction {
                Top => (index, 4),
                Bottom if index + geometry.cols() < geometry.len() => (index + geometry.cols(), 4),
                Bottom => (index, 1),
                Left => (index, 8),
                Right if (index + 1) % geometry.cols() != 0 => (index + 1, 8),
                Right => (index, 2),
            };
            plane[target] |= bit;
        }
    }
    let occupied = plane.iter().filter(|&cell| *cell != 0).count();
    let hash = plane
        .iter()
        .fold(1i32, |hash, &code| hash.wrapping_mul(31).wrapping_add(code));
    (occupied, hash)
}

#[test]
fn public_grid_matches_measured_plane_geometry_and_lifetime() {
    let mut state = initial(939, ScreenSize::Size24x80);
    for (command, expected) in [
        (ACS_BOX, (95, 850_760_577)),
        (CLEAR_UNIT, (95, 850_760_577)),
        (&erase_rectangle(5, 5, 10, 1), (85, 1_213_470_217)),
        (REMOVE_GUI, (85, 1_213_470_217)),
        (CLEAR_ALTERNATE, (85, 1_213_470_217)),
        (CLEAR_UNIT, (85, 1_213_470_217)),
    ] {
        assert_eq!(visible_metrics(&run(&mut state, command)), expected);
    }

    let mut state = initial(939, ScreenSize::Size27x132);
    assert_eq!(visible_metrics(&run(&mut state, ACS_BOX)).0, 95);
    assert_eq!(
        visible_metrics(&run(&mut state, &erase_rectangle(5, 5, 10, 1))).0,
        85
    );
    let alternate = run(&mut state, CLEAR_ALTERNATE);
    assert_eq!(
        (alternate.geometry().rows(), alternate.geometry().cols()),
        (27, 132)
    );
    assert!(alternate.grid().is_empty());
    let normal = run(&mut state, CLEAR_UNIT);
    assert_eq!(
        (normal.geometry().rows(), normal.geometry().cols()),
        (24, 80)
    );
    assert!(normal.grid().is_empty());
}

#[test]
fn public_network_saves_restore_acs_geometry_and_native_line_attributes() {
    let original = [&ACS_BOX[..15], &[8], &ACS_BOX[16..], &[0x11, 5, 5, 0xc1]].concat();
    let other = [
        4, 0x11, 0, 0, 0x15, 0, 0x16, 0xd9, 0x60, 1, 0x81, 0, 0, 0, 4, 8, 11, 4, 0, 15, 11, 3, 3,
        0xff, 0xff, 0xff, 0xff, 0x11, 5, 5, 0xc2,
    ];
    for command in [&[4, 2][..], &[4, 3, 5, 5, 0, 1, 10][..]] {
        let mut state = initial(939, ScreenSize::Size27x132);
        let before = run(&mut state, &original);
        assert_eq!(visible_metrics(&before), (95, 850_760_577));
        let reply_record = build_record(2, command, RecordOptions::default()).unwrap();
        let saved = state.apply_record(&reply_record).unwrap();
        let restore = saved
            .effects
            .iter()
            .find_map(|effect| match effect {
                Effect::SendRecord(bytes) => Some(parse_record(bytes.as_slice()).unwrap().data),
                _ => None,
            })
            .unwrap();
        if command[1] == 2 {
            run(&mut state, CLEAR_ALTERNATE);
        }
        assert_eq!(visible_metrics(&run(&mut state, &other)).0, 11);
        let after = run(&mut state, restore);
        assert_eq!(visible_metrics(&after), visible_metrics(&before));
        assert_eq!(after.geometry(), before.geometry());
        assert_eq!(stroke(&after, 5, 5, GridDirection::Top), Some(STROKE_ONE));
        let index = after.geometry().position(4, 4).unwrap();
        assert!(matches!(
            after.cells()[index].content,
            PublicContent::Glyph { ch: 'A', .. }
        ));
        assert_eq!(
            visible_metrics(&run(&mut state, CLEAR_UNIT)),
            visible_metrics(&before)
        );
    }
}

#[test]
fn message_and_sysreq_public_planes_match_the_measured_in_bounds_host_frames() {
    const BOX_ABOVE_MESSAGE: &[u8] = &[
        4, 0x11, 0, 8, 0x15, 0, 0x16, 0xd9, 0x60, 1, 0x20, 0, 0x20, 0, 4, 8, 11, 4, 0, 17, 5, 40,
        7, 0xff, 0xff, 0xff, 0xff,
    ];
    const DRAW_AND_MESSAGE: &[u8] = &[
        4, 0x11, 0, 0, 0x15, 0, 0x12, 0xd9, 0x60, 1, 0x20, 0, 0x20, 0, 4, 8, 7, 0, 0, 24, 55, 3, 0,
        4, 0x21, 0xf0, 0xf0, 0xf0, 0xf1,
    ];
    let limits = ScreenLimits::default();
    let mut state = initial(939, ScreenSize::Size24x80);
    run(&mut state, CLEAR_UNIT);
    let original = (93, -725_457_519);
    let added = (96, -588_308_083);
    assert_eq!(
        visible_metrics(&run(&mut state, BOX_ABOVE_MESSAGE)),
        original
    );
    assert_eq!(visible_metrics(&run(&mut state, DRAW_AND_MESSAGE)), added);
    let ack = state
        .acknowledge_message()
        .unwrap()
        .screen
        .snapshot(&limits)
        .unwrap();
    assert_eq!(visible_metrics(&ack), original);
    assert_eq!(visible_metrics(&run(&mut state, CLEAR_UNIT)), added);

    for exit in [
        InputAction::Key(InputKey::Reset),
        InputAction::Aid(AidKey::Enter),
    ] {
        let mut state = initial(939, ScreenSize::Size24x80);
        run(&mut state, CLEAR_UNIT);
        run(&mut state, BOX_ABOVE_MESSAGE);
        let opened = state.input(InputAction::Aid(AidKey::SysReq)).unwrap();
        assert!(opened.applied.status.sysreq);
        let public = opened.applied.screen.snapshot(&limits).unwrap();
        assert_eq!(visible_metrics(&public), (53, 748_362_641));
        let closed = state.input(exit).unwrap();
        assert!(!closed.applied.status.sysreq);
        assert_eq!(
            visible_metrics(&closed.applied.screen.snapshot(&limits).unwrap()),
            original
        );
    }
}

fn minor(kind: u8, row: u8, col: u8, flags: u8, stroke: GridStroke) -> [u8; 11] {
    [
        11,
        kind,
        flags,
        row,
        col,
        1,
        1,
        stroke.color,
        stroke.line_style,
        1,
        1,
    ]
}

fn draw(items: &[[u8; 11]]) -> Vec<u8> {
    let length = u16::try_from(11 + 11 * items.len()).unwrap();
    let mut bytes = vec![4, 0x11, 0, 0, 0x15];
    bytes.extend_from_slice(&length.to_be_bytes());
    bytes.extend_from_slice(&[0xd9, 0x60, 1, 0x20, 0, 0x20, 0, 4, 0]);
    for item in items {
        bytes.extend_from_slice(item);
    }
    bytes
}

fn stroke(view: &PublicScreen, row: u8, col: u8, side: GridDirection) -> Option<GridStroke> {
    let index = view
        .geometry()
        .position(usize::from(row - 1), usize::from(col - 1))
        .unwrap();
    view.grid().get(index).and_then(|cell| cell.stroke(side))
}

#[test]
fn coincident_edges_retain_their_strokes_and_independent_erase_on_both_axes() {
    use GridDirection::*;
    for (far, near, far_side, near_side, before, indices) in [
        (
            minor(1, 4, 5, 0, STROKE_ONE),
            minor(0, 5, 5, 0, STROKE_TWO),
            Bottom,
            Top,
            (1, 961_691_005),
            (4, 5),
        ),
        (
            minor(3, 5, 4, 0, STROKE_ONE),
            minor(2, 5, 5, 0, STROKE_TWO),
            Right,
            Left,
            (1, -1_854_641_415),
            (5, 4),
        ),
    ] {
        for ccsid in [37, 939] {
            let mut state = initial(ccsid, ScreenSize::Size24x80);
            let both = run(&mut state, &draw(&[far, near]));
            assert_eq!(visible_metrics(&both), before);
            assert_eq!(
                stroke(&both, indices.0, indices.1, far_side),
                Some(STROKE_ONE)
            );
            assert_eq!(stroke(&both, 5, 5, near_side), Some(STROKE_TWO));
            let at = both.geometry().position(4, 4).unwrap();
            let draws = both.grid_edges().collect::<Vec<_>>();
            assert_eq!(draws.len(), 2);
            assert!(
                draws
                    .iter()
                    .all(|edge| edge.cell == at && edge.side == near_side)
            );
            assert!(draws.iter().any(|edge| edge.stroke == Some(STROKE_ONE)));
            assert!(draws.iter().any(|edge| edge.stroke == Some(STROKE_TWO)));

            let mut erase = near;
            erase[2] = 0x80;
            let left = run(&mut state, &draw(&[erase]));
            assert_eq!(stroke(&left, 5, 5, near_side), None);
            assert_eq!(
                stroke(&left, indices.0, indices.1, far_side),
                Some(STROKE_ONE)
            );
            assert_eq!(visible_metrics(&left), before);
            let changed = minor(near[1], 5, 5, 0, STROKE_ONE);
            let restored = run(&mut state, &draw(&[near, changed]));
            assert_eq!(stroke(&restored, 5, 5, near_side), Some(STROKE_ONE));
            let erased_near = run(&mut state, &erase_rectangle(5, 5, 1, 1));
            assert_eq!(stroke(&erased_near, 5, 5, near_side), None);
            assert_eq!(visible_metrics(&erased_near), before);
            assert_eq!(visible_metrics(&run(&mut state, CLEAR_UNIT)), before);
            assert!(
                run(&mut state, &erase_rectangle(indices.0, indices.1, 1, 1))
                    .grid()
                    .is_empty()
            );
            assert_eq!(stroke(&both, 5, 5, near_side), Some(STROKE_TWO));
        }
    }
}

#[test]
fn screen_corner_edges_never_wrap_to_another_row_or_column() {
    use GridDirection::*;
    let mut state = initial(939, ScreenSize::Size24x80);
    let fixtures = [
        (1, 1, 0, Top),
        (1, 80, 3, Right),
        (24, 1, 2, Left),
        (24, 80, 1, Bottom),
    ];
    let draw_items = fixtures.map(|(row, col, kind, _)| minor(kind, row, col, 0, STROKE_ONE));
    let view = run(&mut state, &draw(&draw_items));
    for (row, col, _, direction) in fixtures {
        assert_eq!(stroke(&view, row, col, direction), Some(STROKE_ONE));
    }
    assert_eq!(visible_metrics(&view).0, 4);
}
