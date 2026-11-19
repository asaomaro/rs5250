use super::*;
use crate::{
    datastream::{DisplayConfig, DisplayState, saved},
    screen::grid::GridDirection,
    terminal_type::ScreenSize,
};

const STYLE_A: GridStroke = GridStroke {
    color: 4,
    line_style: 8,
};
const STYLE_B: GridStroke = GridStroke {
    color: 2,
    line_style: 3,
};
const FLAGS: std::ops::Range<usize> = 30..32;

fn state() -> DisplayState {
    DisplayState::new(
        DisplayConfig {
            ccsid: 939,
            alternate: ScreenSize::Size27x132,
        },
        DisplayLimits::default(),
    )
    .unwrap()
}

fn grid(state: &DisplayState, strokes: &[(usize, GridDirection, GridStroke)]) -> GridPlane {
    if strokes.is_empty() {
        return GridPlane::default();
    }
    let mut grid = GridPlane::new(state.frame.geometry.len());
    for &(owner, direction, stroke) in strokes {
        grid.stroke(owner, direction, Some(stroke));
    }
    grid
}

fn insert_planes(state: &mut DisplayState, source: GridPlane, visible: Option<GridPlane>) {
    state
        .frame
        .replace_saved_grids(source, visible, &mut Ledger::new(state.limits, 0).unwrap());
}

fn encode(state: &DisplayState, region: Region) -> Box<[u8]> {
    saved::encode(
        &state.frame,
        region,
        state.config,
        &state.limits,
        &mut Ledger::new(state.limits, 0).unwrap(),
    )
    .unwrap()
}

fn flags(payload: &[u8]) -> u16 {
    u16::from_be_bytes(payload[FLAGS].try_into().unwrap())
}

fn plan<'a>(state: &DisplayState, payload: &'a [u8]) -> Result<saved::Plan<'a>, DisplayError> {
    saved::plan(
        payload,
        state.config,
        &state.limits,
        &mut Ledger::new(state.limits, 0).unwrap(),
        state.frame.physical_len(),
    )
}

fn restore(state: &mut DisplayState, bytes: &[u8]) {
    let plan = plan(state, bytes).unwrap();
    let mut ledger = Ledger::new(state.limits, state.owned_bytes().unwrap()).unwrap();
    let decoded = saved::decode(plan, &state.limits, &mut ledger).unwrap();
    saved::restore(
        decoded,
        &mut state.frame,
        state.config,
        &state.limits,
        &mut ledger,
    )
    .unwrap();
}

fn set_total(payload: &mut [u8], len: usize) {
    payload[8..12].copy_from_slice(&u32::try_from(len).unwrap().to_be_bytes());
}

#[test]
fn source_tail_uses_network_order_and_collapses_equal_cells() {
    let mut original = state();
    let source = grid(
        &original,
        &[
            (0, GridDirection::Top, STYLE_A),
            (1, GridDirection::Top, STYLE_A),
        ],
    );
    insert_planes(&mut original, source, None);
    let mut payload = encode(&original, Region::full(&original.frame)).into_vec();
    assert_eq!(flags(&payload) & (SOURCE_FLAG | VISIBLE_FLAG), SOURCE_FLAG);
    assert_eq!(&payload[payload.len() - 9..], &[0, 1, 0, 0, 0, 2, 1, 4, 8]);
    let physical = payload.len();
    payload.extend_from_slice(&[4, 0x40]);
    assert_eq!(plan(&original, &payload).unwrap().total, physical);
    let mut restored = state();
    restore(&mut restored, &payload);
    assert_eq!(restored.frame.grid.cells(), original.frame.grid.cells());
    assert_eq!(restored.frame.visible_grid(), original.frame.visible_grid());
}

#[test]
fn divergent_empty_and_nonempty_visible_planes_are_independent() {
    let mut original = state();
    let source = grid(&original, &[(0, GridDirection::Top, STYLE_A)]);
    insert_planes(&mut original, source, Some(GridPlane::default()));
    let payload = encode(&original, Region::full(&original.frame));
    assert_eq!(
        flags(&payload) & (SOURCE_FLAG | VISIBLE_FLAG),
        SOURCE_FLAG | VISIBLE_FLAG
    );
    assert_eq!(&payload[payload.len() - 2..], &[0, 0]);
    let mut current = state();
    restore(&mut current, &payload);
    assert!(current.frame.visible_grid().is_empty());
    assert_eq!(
        current.frame.grid.cells()[0].stroke(GridDirection::Top),
        Some(STYLE_A)
    );
    current
        .frame
        .recompose_grid(&mut Ledger::new(current.limits, 0).unwrap());
    assert_eq!(
        current.frame.visible_grid()[0].stroke(GridDirection::Top),
        Some(STYLE_A)
    );

    let visible = grid(&original, &[(0, GridDirection::Top, STYLE_B)]);
    insert_planes(&mut original, GridPlane::default(), Some(visible));
    let payload = encode(&original, Region::full(&original.frame));
    assert_eq!(flags(&payload) & (SOURCE_FLAG | VISIBLE_FLAG), VISIBLE_FLAG);
    restore(&mut current, &payload);
    assert!(current.frame.grid.cells().is_empty());
    assert_eq!(
        current.frame.visible_grid()[0].stroke(GridDirection::Top),
        Some(STYLE_B)
    );
}

#[test]
fn partial_restore_updates_flat_visible_region_even_when_crossing_a_row() {
    let mut original = state();
    let source = grid(
        &original,
        &[
            (0, GridDirection::Top, STYLE_A),
            (79, GridDirection::Bottom, STYLE_A),
            (80, GridDirection::Top, STYLE_A),
        ],
    );
    let visible = grid(
        &original,
        &[
            (79, GridDirection::Right, STYLE_B),
            (80, GridDirection::Top, STYLE_B),
        ],
    );
    insert_planes(&mut original, source, Some(visible));
    let region = Region::partial(&original.frame, [1, 70, 0, 1, 10]).unwrap();
    assert_eq!(region.width, 16);
    let payload = encode(&original, region);
    let mut current = state();
    let old = grid(
        &current,
        &[
            (0, GridDirection::Top, STYLE_B),
            (79, GridDirection::Bottom, STYLE_B),
        ],
    );
    insert_planes(&mut current, old, None);
    restore(&mut current, &payload);
    let view = current.frame.visible_grid();
    assert_eq!(view[0].stroke(GridDirection::Top), Some(STYLE_B));
    assert_eq!(view[79].stroke(GridDirection::Bottom), Some(STYLE_B));
    assert_eq!(view[79].stroke(GridDirection::Right), Some(STYLE_B));
    assert_eq!(view[80].stroke(GridDirection::Top), Some(STYLE_B));
    assert_eq!(current.frame.grid.cells(), original.frame.grid.cells());
}

#[test]
fn malformed_grid_tails_refuse_invalid_masks_ranges_and_undeclared_bytes() {
    let baseline = state();
    let payload = encode(&baseline, Region::full(&baseline.frame));
    let flag = flags(&payload) | SOURCE_FLAG;
    for tail in [
        &[0, 0][..],
        &[0, 1, 0, 0, 0, 0, 1, 4, 8],
        &[0, 1, 0, 0, 0, 1, 0],
        &[0, 1, 0, 0, 0, 1, 16],
        &[0, 1, 7, 128, 0, 1, 1, 4, 8],
        &[0, 1, 0, 0, 0, 1, 1, 4],
        &[0, 2, 0, 0, 0, 2, 1, 4, 8, 0, 1, 0, 1, 1, 4, 8],
    ] {
        let mut bytes = payload.to_vec();
        bytes[FLAGS].copy_from_slice(&flag.to_be_bytes());
        bytes.extend_from_slice(tail);
        let len = bytes.len();
        set_total(&mut bytes, len);
        assert!(matches!(plan(&baseline, &bytes), Err(INVALID)));
    }
    let mut bytes = payload.to_vec();
    bytes.extend_from_slice(&[0, 0]);
    let len = bytes.len();
    set_total(&mut bytes, len);
    assert!(matches!(plan(&baseline, &bytes), Err(INVALID)));
}

#[test]
fn visible_runs_must_belong_to_the_saved_presentation_area() {
    let baseline = state();
    let region = Region::partial(&baseline.frame, [1, 70, 0, 1, 10]).unwrap();
    let mut bytes = encode(&baseline, region).into_vec();
    let flag = flags(&bytes) | VISIBLE_FLAG;
    bytes[FLAGS].copy_from_slice(&flag.to_be_bytes());
    // A bottom edge of owner 79 displays at 159 and cannot belong to the flat 69..85 area.
    bytes.extend_from_slice(&[0, 1, 0, 79, 0, 1, 2, STYLE_B.color, STYLE_B.line_style]);
    let len = bytes.len();
    set_total(&mut bytes, len);
    assert!(matches!(plan(&baseline, &bytes), Err(INVALID)));
}

#[test]
fn former_outer_edge_keeps_its_presented_cell_through_partial_save_and_restore() {
    let mut original = state();
    let side = GridDirection::Right;
    let owner = 131;
    let mut visible = GridPlane::new(original.frame.geometry.len());
    visible.present_stroke(owner, side, Some(STYLE_B), true);
    insert_planes(&mut original, GridPlane::default(), Some(visible));

    let region = Region::partial(&original.frame, [2, 46, 0, 1, 1]).unwrap();
    let payload = encode(&original, region);
    assert_eq!(flags(&payload) & (SOURCE_FLAG | VISIBLE_FLAG), VISIBLE_FLAG);
    assert_eq!(
        &payload[payload.len() - 9..],
        &[0, 1, 0, 131, 0, 1, 0x80, STYLE_B.color, STYLE_B.line_style]
    );
    let mut current = state();
    let prior_view = grid(&current, &[(owner, side, STYLE_A)]);
    insert_planes(&mut current, GridPlane::default(), Some(prior_view));
    restore(&mut current, &payload);
    let cell = current.frame.visible_grid()[owner];
    assert_eq!(cell.anchored_stroke(side), Some(STYLE_B));
    assert_eq!(cell.stroke(side), Some(STYLE_A));
    assert!(current.frame.grid.cells().is_empty());

    let mut conflicting_source = payload.into_vec();
    let edited_flags = (flags(&conflicting_source) & !VISIBLE_FLAG) | SOURCE_FLAG;
    conflicting_source[FLAGS].copy_from_slice(&edited_flags.to_be_bytes());
    assert!(matches!(plan(&current, &conflicting_source), Err(INVALID)));
}

#[test]
fn encoded_grid_shares_the_saved_payload_limit() {
    let mut original = state();
    let source = grid(&original, &[(0, GridDirection::Top, STYLE_A)]);
    insert_planes(&mut original, source, None);
    let region = Region::full(&original.frame);
    let encoded = encode(&original, region);
    let limits = DisplayLimits {
        max_saved_bytes: encoded.len() - 1,
        ..original.limits
    };
    let mut ledger = Ledger::new(limits, 0).unwrap();
    assert!(matches!(
        saved::encode(
            &original.frame,
            region,
            original.config,
            &limits,
            &mut ledger
        ),
        Err(DisplayError::Limit {
            resource: DisplayResource::SavedBytes,
            ..
        })
    ));
}

#[test]
fn a_saved_grid_and_its_geometry_replace_the_current_alternate_plane() {
    use crate::protocol::gds::{RecordOptions, build_record};

    let mut original = state();
    let source = grid(&original, &[(0, GridDirection::Top, STYLE_A)]);
    insert_planes(&mut original, source, None);
    let payload = encode(&original, Region::full(&original.frame));

    let mut current = state();
    let alternate = build_record(2, &[4, 0x20, 0], RecordOptions::default()).unwrap();
    current.apply_record(&alternate).unwrap();
    assert_eq!(current.frame.geometry.cols(), 132);
    let old = grid(&current, &[(3563, GridDirection::Right, STYLE_B)]);
    insert_planes(&mut current, old, None);
    let body = [&[4, 0x12][..], &payload].concat();
    let record = build_record(2, &body, RecordOptions::default()).unwrap();
    let restored = current.apply_record(&record).unwrap();
    assert_eq!(restored.screen.geometry().cols(), 80);
    assert_eq!(restored.screen.grid(), original.frame.grid.cells());
}

#[test]
fn a_bad_grid_restore_does_not_publish_earlier_commands_in_the_record() {
    use crate::protocol::gds::{RecordOptions, build_record};

    let mut original = state();
    let source = grid(&original, &[(0, GridDirection::Top, STYLE_A)]);
    insert_planes(&mut original, source, None);
    let mut payload = encode(&original, Region::full(&original.frame)).into_vec();
    let bad_mask = payload.len() - 3;
    payload[bad_mask] = 0;
    let body = [&[4, 0x11, 0, 0, 0xc1, 4, 0x12][..], &payload].concat();
    let record = build_record(2, &body, RecordOptions::default()).unwrap();
    assert!(matches!(original.apply_record(&record), Err(INVALID)));
    assert_eq!(original.frame.cells[0].host, 0);
    assert_eq!(
        original.frame.grid.cells()[0].stroke(GridDirection::Top),
        Some(STYLE_A)
    );
}
