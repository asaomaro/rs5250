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
