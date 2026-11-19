use super::*;
use crate::{
    datastream::{DisplayConfig, DisplayState},
    protocol::gds::{RecordOptions, build_record},
    terminal_type::ScreenSize,
};

const BOX: [u8; 11] = [11, 4, 0, 5, 5, 40, 8, 0xff, 0xff, 0xff, 0xff];
const DEFAULT: GridStroke = GridStroke {
    color: 4,
    line_style: 8,
};

fn session(alternate: ScreenSize) -> DisplayState {
    DisplayState::new(
        DisplayConfig {
            ccsid: 939,
            alternate,
        },
        DisplayLimits::default(),
    )
    .unwrap()
}

fn structured(kind: u8, bytes: &[u8]) -> Vec<u8> {
    let mut result = vec![0x15];
    result.extend_from_slice(&u16::try_from(bytes.len() + 4).unwrap().to_be_bytes());
    result.extend_from_slice(&[0xd9, kind]);
    result.extend_from_slice(bytes);
    result
}

fn major(items: &[&[u8]]) -> Vec<u8> {
    let mut body = vec![1, 0x20, 0, 0x20, 0, DEFAULT.color, DEFAULT.line_style];
    for item in items {
        body.extend_from_slice(item);
    }
    structured(0x60, &body)
}

fn apply(state: &mut DisplayState, body: &[u8]) -> Result<(), DisplayError> {
    let wire = build_record(2, body, RecordOptions::default()).unwrap();
    state.apply_record(&wire).map(|_| ())
}

fn wtd(state: &mut DisplayState, orders: &[u8]) -> Result<(), DisplayError> {
    apply(state, &[&[4, 0x11, 0, 0][..], orders].concat())
}

fn edge(state: &DisplayState, row: usize, col: usize, side: GridDirection) -> Option<GridStroke> {
    let index = state.frame.geometry.position(row - 1, col - 1).unwrap();
    state
        .frame
        .grid
        .cells()
        .get(index)
        .and_then(|cell| cell.stroke(side))
}

#[test]
fn all_minor_shapes_use_only_their_directions_and_intervals() {
    use GridDirection::*;
    for (kind, expected) in [
        (0, vec![(4, 5, Top), (6, 5, Top)]),
        (1, vec![(4, 5, Bottom), (6, 5, Bottom)]),
        (2, vec![(4, 5, Left), (4, 7, Left)]),
        (3, vec![(4, 5, Right), (4, 7, Right)]),
        (
            4,
            vec![(4, 5, Top), (7, 5, Bottom), (4, 5, Left), (4, 8, Right)],
        ),
        (
            5,
            vec![(4, 5, Top), (6, 5, Top), (4, 5, Left), (4, 8, Right)],
        ),
        (
            6,
            vec![(4, 5, Top), (7, 5, Bottom), (4, 5, Left), (4, 7, Left)],
        ),
        (
            7,
            vec![(4, 5, Top), (6, 5, Top), (4, 5, Left), (4, 7, Left)],
        ),
    ] {
        let mut state = session(ScreenSize::Size24x80);
        let field = [11, kind, 0, 4, 5, 4, 4, 0xff, 0xff, 2, 2];
        wtd(&mut state, &major(&[&field])).unwrap();
        for (row, col, side) in expected {
            assert_eq!(edge(&state, row, col, side), Some(DEFAULT), "minor {kind}");
        }
        assert_eq!(edge(&state, 3, 5, Top), None);
        assert_eq!(edge(&state, 9, 5, Left), None);
        assert_eq!(state.frame.controls.write_address, 0);
    }
}

#[test]
fn reduced_minor_lengths_and_explicit_colors_are_resolved_within_the_fields() {
    use GridDirection::*;
    let mut state = session(ScreenSize::Size24x80);
    let first = [7, 0, 0, 1, 1, 2, 0];
    let last = [9, 3, 0, 24, 80, 0, 1, 0x17, 0x18];
    wtd(&mut state, &major(&[&first, &last])).unwrap();
    assert_eq!(edge(&state, 1, 2, Top), Some(DEFAULT));
    assert_eq!(edge(&state, 1, 3, Top), None);
    assert_eq!(
        edge(&state, 24, 80, Right),
        Some(GridStroke {
            color: 0x17,
            line_style: 0x18
        })
    );
    assert_eq!(edge(&state, 24, 79, Right), None);
}

#[test]
fn gui_removal_and_same_size_clear_preserve_grid_but_resize_releases_ownership() {
    use GridDirection::*;
    let mut normal = session(ScreenSize::Size24x80);
    wtd(&mut normal, &major(&[&BOX])).unwrap();
    wtd(&mut normal, &structured(0x5f, &[0; 3])).unwrap();
    apply(&mut normal, &[4, 0x40]).unwrap();
    apply(&mut normal, &[4, 0x20, 0]).unwrap();
    assert_eq!(edge(&normal, 5, 5, Top), Some(DEFAULT));

    let mut alternate = session(ScreenSize::Size27x132);
    let before = alternate.owned_bytes().unwrap();
    wtd(&mut alternate, &major(&[&BOX])).unwrap();
    assert_eq!(
        alternate.owned_bytes().unwrap() - before,
        1920 * size_of::<GridCell>()
    );
    apply(&mut alternate, &[4, 0x20, 0]).unwrap();
    assert_eq!(alternate.frame.geometry.cols(), 132);
    assert_eq!(alternate.frame.grid_bytes(), 0);
    apply(&mut alternate, &[4, 0x40]).unwrap();
    assert_eq!(alternate.frame.geometry.cols(), 80);
    assert_eq!(edge(&alternate, 5, 5, Top), None);
}

#[test]
fn minor_erase_rectangle_and_short_clear_release_only_their_own_edges() {
    use GridDirection::*;
    let mut state = session(ScreenSize::Size24x80);
    wtd(&mut state, &major(&[&BOX])).unwrap();
    let rect = structured(0x61, &[1, 0, 0, 5, 5, 10, 1]);
    wtd(&mut state, &rect).unwrap();
    assert_eq!(edge(&state, 5, 14, Top), None);
    assert_eq!(edge(&state, 5, 15, Top), Some(DEFAULT));
    assert_eq!(edge(&state, 6, 5, Left), Some(DEFAULT));

    let mut erase = BOX;
    erase[2] = 0x80;
    wtd(&mut state, &major(&[&erase])).unwrap();
    assert_eq!(state.frame.grid_bytes(), 0);
    wtd(&mut state, &major(&[&BOX])).unwrap();
    wtd(&mut state, &structured(0x60, &[1, 0x80, 0, 0, 0])).unwrap();
    assert_eq!(state.frame.grid_bytes(), 0);
    wtd(&mut state, &major(&[&BOX])).unwrap();
    wtd(&mut state, &structured(0x60, &[1, 0, 0, 0x80, 0])).unwrap();
    assert_eq!(state.frame.grid_bytes(), 0);
}

#[test]
fn invalid_minor_does_not_publish_the_previous_minor_or_command_prefix() {
    use GridDirection::*;
    let mut state = session(ScreenSize::Size24x80);
    wtd(&mut state, &[0xc1]).unwrap();
    wtd(&mut state, &major(&[&BOX])).unwrap();
    let valid = [7, 0, 0, 1, 1, 1, 0];
    let invalid = [11, 0, 0, 24, 80, 1, 0, 1, 1, 2, 1];
    let combined = [&[0xc2][..], &major(&[&valid, &invalid])].concat();
    assert!(matches!(
        wtd(&mut state, &combined),
        Err(DisplayError::InvalidAddress { .. })
    ));
    assert_eq!(state.frame.cells[0].host, 0xc1);
    assert_eq!(state.frame.cells[1].host, 0);
    assert_eq!(edge(&state, 1, 1, Top), None);
    assert_eq!(edge(&state, 5, 5, Top), Some(DEFAULT));
    for body in [
        vec![1, 0x80, 0, 0, 0, 0],
        vec![2, 0x80, 0, 0, 0],
        vec![1, 0x80, 0, 0, 0, 4, 8, 11, 4, 0, 5],
    ] {
        assert!(matches!(
            wtd(&mut state, &structured(0x60, &body)),
            Err(DisplayError::InvalidOrder { .. })
        ));
        assert_eq!(edge(&state, 5, 5, Top), Some(DEFAULT));
    }
}

#[test]
fn retained_and_working_budgets_cover_the_first_grid_allocation() {
    let mut state = session(ScreenSize::Size24x80);
    let retained = state.owned_bytes().unwrap();
    let bytes = 1920 * size_of::<GridCell>();
    state.limits.max_retained_bytes = retained + bytes - 1;
    let wtd_box = major(&[&BOX]);
    assert!(matches!(
        wtd(&mut state, &wtd_box),
        Err(DisplayError::Limit {
            resource: DisplayResource::RetainedBytes,
            ..
        })
    ));
    assert_eq!(state.owned_bytes().unwrap(), retained);
    state.limits.max_retained_bytes += 1;
    state.limits.max_working_bytes = retained * 2 + bytes - 1;
    assert!(matches!(
        wtd(&mut state, &wtd_box),
        Err(DisplayError::Limit {
            resource: DisplayResource::WorkingBytes,
            ..
        })
    ));
    assert_eq!(state.owned_bytes().unwrap(), retained);
    state.limits.max_working_bytes = DisplayLimits::default().max_working_bytes;
    wtd(&mut state, &wtd_box).unwrap();
    assert_eq!(state.owned_bytes().unwrap(), retained + bytes);
}

#[test]
fn grid_projection_is_owned_and_uses_the_snapshot_work_budget() {
    use crate::screen::{
        error::{ScreenError, ScreenResource},
        limits::ScreenLimits,
    };
    let mut state = session(ScreenSize::Size24x80);
    let standard = ScreenLimits::default();
    assert!(state.screen(&standard).unwrap().grid().is_empty());
    wtd(&mut state, &major(&[&BOX])).unwrap();
    let screen = state.screen(&standard).unwrap();
    let pixel = screen.geometry().position(4, 4).unwrap();
    assert_eq!(
        screen.grid()[pixel].stroke(GridDirection::Top),
        Some(DEFAULT)
    );
    let constrained = ScreenLimits {
        max_work: 3 * 1920 - 1,
        ..standard
    };
    assert!(matches!(
        screen.snapshot(&constrained),
        Err(ScreenError::Limit {
            resource: ScreenResource::Work,
            ..
        })
    ));
    let owned = screen
        .snapshot(&ScreenLimits {
            max_work: 3 * 1920,
            ..standard
        })
        .unwrap();
    wtd(&mut state, &structured(0x60, &[1, 0x80, 0, 0, 0])).unwrap();
    assert!(state.screen(&standard).unwrap().grid().is_empty());
    assert_eq!(owned.grid().len(), 1920);
    assert_eq!(
        owned.grid()[pixel].stroke(GridDirection::Top),
        Some(DEFAULT)
    );
}

#[test]
fn grid_network_snapshots_and_an_empty_restore_apply_without_losing_source_state() {
    use crate::datastream::saved;
    let mut state = session(ScreenSize::Size24x80);
    let source = session(ScreenSize::Size24x80);
    let bytes = saved::encode(
        &source.frame,
        saved::Region::full(&source.frame),
        source.config,
        &source.limits,
        &mut Ledger::new(source.limits, 0).unwrap(),
    )
    .unwrap();
    let restore = [&[4, 0x12][..], &bytes].concat();
    wtd(&mut state, &major(&[&BOX])).unwrap();
    apply(&mut state, &[4, 0x02]).unwrap();
    apply(&mut state, &[4, 0x03, 1, 1, 0, 1, 1]).unwrap();
    assert_eq!(edge(&state, 5, 5, GridDirection::Top), Some(DEFAULT));
    apply(&mut state, &restore).unwrap();
    assert_eq!(state.frame.grid_bytes(), 0);

    wtd(&mut state, &major(&[&BOX])).unwrap();

    let mut erase = BOX;
    erase[2] = 0x80;
    wtd(&mut state, &major(&[&erase])).unwrap();
    apply(&mut state, &[4, 0x02]).unwrap();
    apply(&mut state, &restore).unwrap();
    assert_eq!(state.frame.grid_bytes(), 0);
}

const MESSAGE_TOP: [u8; 11] = [11, 0, 0, 24, 10, 2, 3, 0xff, 0xff, 1, 1];
const MESSAGE_BOTTOM: [u8; 11] = [11, 1, 0, 23, 10, 6, 2, 0xff, 0xff, 2, 1];

fn visible_edge(
    state: &DisplayState,
    row: usize,
    col: usize,
    side: GridDirection,
) -> Option<GridStroke> {
    let index = state.frame.geometry.position(row - 1, col - 1).unwrap();
    state.frame.visible_grid().get(index)?.stroke(side)
}

fn full_restore(source: &DisplayState) -> Vec<u8> {
    use crate::datastream::saved;
    let bytes = saved::encode(
        &source.frame,
        saved::Region::full(&source.frame),
        source.config,
        &source.limits,
        &mut Ledger::new(source.limits, 0).unwrap(),
    )
    .unwrap();
    [&[4, 0x12][..], &bytes].concat()
}

#[test]
fn wec_saves_the_visible_row_before_same_record_grid_edits_are_composed() {
    use GridDirection::{Bottom, Top};
    let mut state = session(ScreenSize::Size24x80);
    wtd(&mut state, &major(&[&MESSAGE_BOTTOM])).unwrap();
    let old = visible_edge(&state, 23, 10, Bottom).unwrap();
    let record = [
        &[4, 0x11, 0, 0][..],
        &major(&[&MESSAGE_TOP]),
        &[4, 0x21, 0xc1],
    ]
    .concat();
    apply(&mut state, &record).unwrap();
    let new = visible_edge(&state, 24, 10, Top).unwrap();
    assert_eq!(visible_edge(&state, 23, 10, Bottom), Some(old));
    assert!(state.aux.message.is_some());
    assert!(state.pending.is_none());

    state.acknowledge_message().unwrap();
    assert!(state.aux.message.is_none());
    assert_eq!(visible_edge(&state, 23, 10, Bottom), Some(old));
    assert_eq!(visible_edge(&state, 24, 10, Top), None);
    assert_eq!(edge(&state, 24, 10, Top), Some(new));

    wtd(&mut state, &[0x11, 1, 10, 0xc2]).unwrap();
    assert_eq!(visible_edge(&state, 24, 10, Top), Some(new));
}

#[test]
fn wec_ack_after_network_restore_replaces_the_saved_row_only() {
    use GridDirection::{Bottom, Top};
    let mut source = session(ScreenSize::Size24x80);
    wtd(&mut source, &major(&[&BOX, &MESSAGE_TOP])).unwrap();
    let restored = visible_edge(&source, 24, 10, Top).unwrap();

    let mut state = session(ScreenSize::Size24x80);
    wtd(&mut state, &major(&[&MESSAGE_BOTTOM])).unwrap();
    let original = visible_edge(&state, 23, 10, Bottom).unwrap();
    apply(&mut state, &[4, 0x21, 0xc1]).unwrap();
    apply(&mut state, &full_restore(&source)).unwrap();
    assert!(state.aux.message.is_some());
    assert_eq!(visible_edge(&state, 23, 10, Bottom), None);
    assert_eq!(visible_edge(&state, 24, 10, Top), Some(restored));
    assert_eq!(visible_edge(&state, 5, 5, Top), Some(DEFAULT));

    state.acknowledge_message().unwrap();
    assert_eq!(visible_edge(&state, 23, 10, Bottom), Some(original));
    assert_eq!(visible_edge(&state, 24, 10, Top), None);
    assert_eq!(visible_edge(&state, 5, 5, Top), Some(DEFAULT));
    assert_eq!(edge(&state, 23, 10, Bottom), None);
    assert_eq!(edge(&state, 24, 10, Top), Some(restored));

    apply(&mut state, &[4, 0x40]).unwrap();
    assert_eq!(visible_edge(&state, 23, 10, Bottom), None);
    assert_eq!(visible_edge(&state, 24, 10, Top), Some(restored));
    assert_eq!(visible_edge(&state, 5, 5, Top), Some(DEFAULT));
}

#[test]
fn wec_saves_an_empty_row_before_the_first_grid_arrives() {
    use GridDirection::Top;
    let mut state = session(ScreenSize::Size24x80);
    let record = [
        &[4, 0x11, 0, 0][..],
        &major(&[&MESSAGE_TOP]),
        &[4, 0x21, 0xc1],
    ]
    .concat();
    apply(&mut state, &record).unwrap();
    let drawn = visible_edge(&state, 24, 10, Top).unwrap();
    state.acknowledge_message().unwrap();
    assert!(state.frame.visible_grid().is_empty());
    assert_eq!(edge(&state, 24, 10, Top), Some(drawn));
    apply(&mut state, &[4, 0x40]).unwrap();
    assert_eq!(visible_edge(&state, 24, 10, Top), Some(drawn));
}

#[test]
fn a_message_grid_copy_must_fit_before_the_row_is_replaced() {
    use crate::datastream::frame::PhysicalCell;
    let mut state = session(ScreenSize::Size24x80);
    wtd(&mut state, &major(&[&MESSAGE_BOTTOM])).unwrap();
    let geometry = state.frame.geometry;
    let retained = state.owned_bytes().unwrap();
    let row_bytes = geometry.cols() * size_of::<PhysicalCell>();
    let view_bytes = geometry.len() * size_of::<GridCell>();
    // The original frame, copied view and characters fit. The saved edges themselves do not.
    state.limits.max_retained_bytes = retained + row_bytes + view_bytes;
    assert!(matches!(
        apply(&mut state, &[4, 0x21, 0xc1]),
        Err(DisplayError::Limit {
            resource: DisplayResource::RetainedBytes,
            ..
        })
    ));
    assert_eq!(state.owned_bytes().unwrap(), retained);
    assert!(state.aux.message.is_none());
    assert_eq!(
        visible_edge(&state, 23, 10, GridDirection::Bottom),
        Some(DEFAULT)
    );
}

#[test]
fn sysreq_locally_hides_and_restores_the_message_row_with_reset_and_enter() {
    use crate::{
        aid_keys::AidKey,
        datastream::input::{InputAction, InputKey},
    };
    use GridDirection::{Bottom, Top};
    for exit in [
        InputAction::Key(InputKey::Reset),
        InputAction::Aid(AidKey::Enter),
    ] {
        let mut state = session(ScreenSize::Size24x80);
        wtd(&mut state, &major(&[&BOX, &MESSAGE_TOP, &MESSAGE_BOTTOM])).unwrap();
        let before = state.frame.visible_grid().to_vec();
        let opened = state.input(InputAction::Aid(AidKey::SysReq)).unwrap();
        assert!(opened.applied.status.sysreq);
        assert_eq!(visible_edge(&state, 5, 5, Top), Some(DEFAULT));
        assert_eq!(visible_edge(&state, 24, 10, Top), None);
        assert_eq!(visible_edge(&state, 23, 10, Bottom), None);
        assert_eq!(edge(&state, 23, 10, Bottom), Some(DEFAULT));

        state.input(InputAction::Character('X')).unwrap();
        let closed = state.input(exit).unwrap();
        assert!(!closed.applied.status.sysreq);
        assert_eq!(state.frame.visible_grid(), before);
    }
}

#[test]
fn sysreq_releases_the_original_host_tape_then_recomposes_the_new_grid() {
    use crate::{
        aid_keys::AidKey,
        datastream::input::{InputAction, InputKey},
    };
    let mut state = session(ScreenSize::Size24x80);
    wtd(&mut state, &major(&[&BOX])).unwrap();
    state.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    wtd(&mut state, &major(&[&MESSAGE_TOP])).unwrap();
    assert!(state.pending.is_some());
    assert!(state.aux.sysreq.is_some());
    assert_eq!(edge(&state, 24, 10, GridDirection::Top), None);
    state.input(InputAction::Key(InputKey::Reset)).unwrap();
    assert!(state.pending.is_none());
    assert!(state.aux.sysreq.is_none());
    assert_eq!(
        visible_edge(&state, 24, 10, GridDirection::Top),
        Some(DEFAULT)
    );
    assert_eq!(
        visible_edge(&state, 5, 5, GridDirection::Top),
        Some(DEFAULT)
    );
}

#[test]
fn sysreq_ack_after_network_restore_recovers_the_saved_view_only() {
    use crate::{
        aid_keys::AidKey,
        datastream::input::{InputAction, InputKey},
    };
    use GridDirection::{Bottom, Top};
    let mut source = session(ScreenSize::Size24x80);
    wtd(&mut source, &major(&[&BOX, &MESSAGE_TOP])).unwrap();

    let mut state = session(ScreenSize::Size24x80);
    wtd(&mut state, &major(&[&MESSAGE_BOTTOM])).unwrap();
    state.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    apply(&mut state, &full_restore(&source)).unwrap();
    assert!(state.aux.sysreq.is_some());
    assert_eq!(state.frame.visible_grid(), source.frame.visible_grid());
    state.input(InputAction::Key(InputKey::Reset)).unwrap();

    assert_eq!(visible_edge(&state, 23, 10, Bottom), Some(DEFAULT));
    assert_eq!(visible_edge(&state, 24, 10, Top), None);
    assert_eq!(visible_edge(&state, 5, 5, Top), None);
    assert_eq!(state.frame.grid.cells(), source.frame.grid.cells());
    apply(&mut state, &[4, 0x40]).unwrap();
    assert_eq!(state.frame.visible_grid(), source.frame.visible_grid());
}

#[test]
fn sysreq_resize_recovers_flat_visible_positions_and_current_host_source() {
    use crate::{
        aid_keys::AidKey,
        datastream::input::{InputAction, InputKey},
    };
    use GridDirection::{Bottom, Left, Right, Top};
    let mut source = session(ScreenSize::Size27x132);
    wtd(&mut source, &major(&[&BOX])).unwrap();
    let mut state = session(ScreenSize::Size27x132);
    apply(&mut state, &[4, 0x20, 0]).unwrap();
    const OLD_BOTTOM: [u8; 11] = [11, 1, 0, 3, 5, 2, 1, 1, 3, 1, 1];
    const OLD_RIGHT: [u8; 11] = [11, 3, 0, 1, 80, 1, 1, 2, 6, 1, 1];
    const OLD_OUTER_RIGHT: [u8; 11] = [11, 3, 0, 1, 132, 1, 1, 4, 7, 1, 1];
    const CLIPPED: [u8; 11] = [11, 0, 0, 26, 10, 2, 1, 3, 8, 1, 1];
    wtd(
        &mut state,
        &major(&[&OLD_BOTTOM, &OLD_RIGHT, &OLD_OUTER_RIGHT, &CLIPPED]),
    )
    .unwrap();
    let previous = state.frame.geometry;
    let old_visible = state.frame.visible_grid();
    let bottom_owner = previous.position(2, 4).unwrap();
    let right_owner = previous.position(0, 79).unwrap();
    let bottom = old_visible[bottom_owner].stroke(Bottom).unwrap();
    let right = old_visible[right_owner].stroke(Right).unwrap();
    let outer_right = previous.position(0, 131).unwrap();
    let outer_stroke = old_visible[outer_right].stroke(Right).unwrap();
    let bottom_position = Bottom.displayed_at(bottom_owner, previous);
    let right_position = Right.displayed_at(right_owner, previous);

    state.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    apply(&mut state, &full_restore(&source)).unwrap();
    state.input(InputAction::Key(InputKey::Reset)).unwrap();
    let current = state.frame.geometry;
    let restored = state.frame.visible_grid();
    assert_eq!((current.rows(), current.cols()), (24, 80));
    assert_eq!(
        restored[bottom_position - current.cols()].stroke(Bottom),
        Some(bottom)
    );
    assert_eq!(restored[bottom_owner].stroke(Bottom), None);
    assert_eq!(restored[right_position].anchored_stroke(Left), Some(right));
    assert_eq!(
        restored[outer_right].anchored_stroke(Right),
        Some(outer_stroke)
    );
    assert_eq!(restored[outer_right].stroke(Right), None);
    assert!(restored.iter().all(|cell| cell.stroke(Top).is_none()));
    assert_eq!(state.frame.grid.cells(), source.frame.grid.cells());
}

#[test]
fn sysreq_grid_copy_and_current_view_share_the_retained_budget() {
    use crate::{aid_keys::AidKey, datastream::input::InputAction};
    let mut state = session(ScreenSize::Size24x80);
    wtd(&mut state, &major(&[&BOX, &MESSAGE_TOP])).unwrap();
    let before = state.frame.visible_grid().to_vec();
    let retained = state.owned_bytes().unwrap();
    let snapshot = state.frame.arrays_bytes(&state.limits).unwrap();
    state.limits.max_retained_bytes = retained + snapshot;
    assert!(matches!(
        state.input(InputAction::Aid(AidKey::SysReq)),
        Err(DisplayError::Limit {
            resource: DisplayResource::RetainedBytes,
            ..
        })
    ));
    assert!(state.aux.sysreq.is_none());
    assert_eq!(state.frame.visible_grid(), before);
    assert_eq!(state.owned_bytes().unwrap(), retained);
}

#[test]
fn sysreq_continuation_accepts_all_alternate_columns_with_grid() {
    use crate::{
        aid_keys::AidKey,
        datastream::{effects::Effect, input::InputAction},
        protocol::gds,
    };
    let mut state = session(ScreenSize::Size27x132);
    apply(&mut state, &[4, 0x20, 0]).unwrap();
    wtd(&mut state, &major(&[&BOX, &MESSAGE_TOP])).unwrap();
    state.input(InputAction::Aid(AidKey::SysReq)).unwrap();
    wtd(&mut state, &[0x11, 1, 10, 0xc2]).unwrap();
    for column in 0..130 {
        assert!(
            state.input(InputAction::Character('A')).is_ok(),
            "input at column {column} with ledger {:?}",
            state.pending.as_ref().unwrap().usage(),
        );
    }
    let completed = state.input(InputAction::Aid(AidKey::Enter)).unwrap();
    let reply = completed
        .applied
        .effects
        .iter()
        .find_map(|effect| match effect {
            Effect::SendRecord(bytes) => Some(gds::parse_record(bytes.as_slice()).unwrap()),
            _ => None,
        })
        .unwrap();
    assert_eq!(reply.data, &[0xc1; 130]);
    assert!(state.pending.is_none());
    assert_eq!(
        visible_edge(&state, 5, 5, GridDirection::Top),
        Some(DEFAULT)
    );
}

#[test]
fn in_flight_source_update_can_have_a_deliberately_empty_view() {
    use crate::{datastream::transaction::Transaction, screen::limits::ScreenLimits};
    let mut state = session(ScreenSize::Size24x80);
    let mut trial = Transaction::begin(&state, 0).unwrap();
    let definition = major(&[&BOX]);
    define(
        &definition[5..],
        0,
        &mut trial.frame,
        &state.limits,
        &mut trial.ledger,
    )
    .unwrap();
    assert_eq!(trial.frame.grid.cells().len(), 1920);
    assert!(trial.frame.visible_grid().is_empty());
    assert!(trial.project(&state.limits).unwrap().grid().is_empty());

    wtd(&mut state, &definition).unwrap();
    assert_eq!(
        state.screen(&ScreenLimits::default()).unwrap().grid().len(),
        1920
    );
}

#[test]
fn an_independent_local_input_preserves_visible_grid_until_the_next_host_record() {
    use crate::{
        datastream::input::{InputAction, InputKey},
        screen::limits::ScreenLimits,
    };
    let mut state = session(ScreenSize::Size24x80);
    wtd(&mut state, &major(&[&BOX])).unwrap();
    let mut ledger = Ledger::new(state.limits, state.owned_bytes().unwrap()).unwrap();
    state
        .frame
        .preserve_grid_view(&state.limits, &mut ledger)
        .unwrap();
    state.frame.grid = GridPlane::default();

    let local = state
        .input(InputAction::Key(InputKey::ToggleInsert))
        .unwrap();
    assert_eq!(local.applied.screen.grid().len(), 1920);
    assert!(state.frame.grid.cells().is_empty());
    wtd(&mut state, &[0xc1]).unwrap();
    assert!(
        state
            .screen(&ScreenLimits::default())
            .unwrap()
            .grid()
            .is_empty()
    );
}

#[test]
fn separate_visible_and_source_owners_share_the_existing_retained_limit() {
    let mut state = session(ScreenSize::Size24x80);
    let definition = major(&[&BOX]);
    wtd(&mut state, &definition).unwrap();
    let current = state.owned_bytes().unwrap();
    let grid = state.frame.grid_bytes();
    state.limits.max_retained_bytes = current + grid - 1;
    assert!(matches!(
        wtd(&mut state, &definition),
        Err(DisplayError::Limit {
            resource: DisplayResource::RetainedBytes,
            ..
        })
    ));
    assert_eq!(state.frame.grid_bytes(), grid);
    state.limits.max_retained_bytes += 1;
    wtd(&mut state, &definition).unwrap();
    assert_eq!(state.frame.grid_bytes(), grid);
    assert_eq!(state.owned_bytes().unwrap(), current);
}

#[test]
fn visible_rectangle_removes_coincident_targets_before_the_source_is_recomposed() {
    use crate::datastream::transaction::Transaction;
    use GridDirection::*;
    for (far, near, retained_owner, direction) in [
        ([7, 1, 0, 4, 5, 1, 0], [7, 0, 0, 5, 5, 1, 0], (3, 4), Bottom),
        ([7, 3, 0, 5, 4, 0, 1], [7, 2, 0, 5, 5, 0, 1], (4, 3), Right),
    ] {
        let mut state = session(ScreenSize::Size24x80);
        wtd(&mut state, &major(&[&far, &near])).unwrap();
        let owner = state
            .frame
            .geometry
            .position(retained_owner.0, retained_owner.1)
            .unwrap();
        let mut trial = Transaction::begin(&state, 0).unwrap();
        clear_rectangle(
            &[1, 0, 0, 5, 5, 1, 1],
            0,
            &mut trial.frame,
            &state.limits,
            &mut trial.ledger,
        )
        .unwrap();
        assert_eq!(
            trial.frame.grid.cells()[owner].stroke(direction),
            Some(DEFAULT)
        );
        assert!(trial.frame.visible_grid().is_empty());
        assert_eq!(trial.frame.grid_view_bytes(), 0);
        trial.frame.recompose_grid(&mut trial.ledger);
        assert_eq!(
            trial.frame.visible_grid()[owner].stroke(direction),
            Some(DEFAULT)
        );
    }
}

#[test]
fn grid_reset_flags_distinguish_erasing_the_source_and_erasing_the_visible_plane() {
    use crate::datastream::transaction::Transaction;
    let mut state = session(ScreenSize::Size24x80);
    wtd(&mut state, &major(&[&BOX])).unwrap();
    for (before, after, visible) in [(0x80, 0, true), (0x81, 0, false), (0, 0x80, true)] {
        let mut trial = Transaction::begin(&state, 0).unwrap();
        define(
            &[1, before, 0, after, 0],
            0,
            &mut trial.frame,
            &state.limits,
            &mut trial.ledger,
        )
        .unwrap();
        assert!(trial.frame.grid.cells().is_empty());
        assert_eq!(!trial.frame.visible_grid().is_empty(), visible);
        trial.frame.recompose_grid(&mut trial.ledger);
        assert!(trial.frame.visible_grid().is_empty());
    }
}

#[test]
fn visible_edge_coordinates_do_not_move_past_the_terminal_border() {
    let geometry = Geometry::new(24, 80, &DisplayLimits::default().screen).unwrap();
    let corners = [
        (GridDirection::Top, 0, 0),
        (GridDirection::Bottom, 1919, 1919),
        (GridDirection::Right, 79, 79),
        (GridDirection::Right, 78, 79),
        (GridDirection::Bottom, 79, 159),
        (GridDirection::Left, 80, 80),
    ];
    for (edge, owner, expected) in corners {
        assert_eq!(edge.displayed_at(owner, geometry), expected);
    }
}
