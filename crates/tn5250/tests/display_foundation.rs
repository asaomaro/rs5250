use ts5250_tn5250::{
    datastream::{
        DisplayConfig, DisplayState,
        error::{DisplayError, DisplayResource as D},
        limits::DisplayLimits,
    },
    screen::{
        error::{ScreenError, ScreenResource as R},
        limits::ScreenLimits,
        model::PublicContent,
    },
    terminal_type::ScreenSize,
};

/// Initial normal geometry is independent of the configured alternate model and has no implicit clear marker.
#[test]
fn initial_display_is_all_null_and_projects_without_node_or_acs() {
    for ccsid in [37, 939, 1399] {
        for alternate in [ScreenSize::Size24x80, ScreenSize::Size27x132] {
            let limits = DisplayLimits::default();
            let state = DisplayState::new(DisplayConfig { ccsid, alternate }, limits).unwrap();
            let screen = state.screen(&limits.screen).unwrap();
            assert_eq!(
                (screen.geometry().rows(), screen.geometry().cols()),
                (24, 80)
            );
            assert!(screen.fields().is_empty());
            assert!(!screen.navigation().cursor_progress);
            let public = screen.snapshot(&limits.screen).unwrap();
            assert_eq!(public.cells().len(), 1920);
            assert!(
                public
                    .cells()
                    .iter()
                    .all(|c| c.content == PublicContent::Null)
            );
            assert_eq!(screen.text(&limits.screen).unwrap(), " ".repeat(1920));
            assert!(!format!("{state:?}").contains("host"));
        }
    }
}

/// Every native safety resource has a stable exact bound, and overflow cannot wrap into an accepted cost.
#[test]
fn display_limits_defaults_exact_zero_and_overflow() {
    let l = DisplayLimits::default();
    let resources = [
        D::InputBytes,
        D::Commands,
        D::FieldControls,
        D::Effects,
        D::SavedBytes,
        D::RetainedBytes,
        D::WorkingBytes,
    ];
    assert_eq!(
        resources.map(|r| l.limit(r)),
        [65535, 4096, 128, 4096, 60000, 2097152, 33554432]
    );
    for r in resources {
        let n = l.limit(r);
        assert_eq!(l.check(r, n), Ok(()));
        assert!(l.check(r, n + 1).is_err());
        assert_eq!(l.checked_add(r, n - 1, 1), Ok(n));
        assert_eq!(l.checked_product(r, n, 1), Ok(n));
        assert!(l.checked_add(r, usize::MAX, 1).is_err());
        assert!(l.checked_product(r, usize::MAX, 2).is_err());
        assert_eq!(l.checked_product(r, usize::MAX, 0), Ok(0));
    }
    let zero = DisplayLimits {
        max_input_bytes: 0,
        max_commands: 0,
        max_field_controls: 0,
        max_effects: 0,
        max_saved_bytes: 0,
        max_retained_bytes: 0,
        max_working_bytes: 0,
        ..l
    };
    for r in resources {
        assert_eq!(zero.check(r, 0), Ok(()));
        assert!(zero.check(r, 1).is_err());
    }
}

/// Constructor preflight rejects an unrepresentable initial frame before storing an unusable owner.
#[test]
fn initial_frame_rejects_unknown_encoding_and_too_small_native_budgets() {
    let l = DisplayLimits::default();
    let cfg = DisplayConfig {
        ccsid: 37,
        alternate: ScreenSize::Size27x132,
    };
    assert!(matches!(
        DisplayState::new(
            DisplayConfig {
                ccsid: u32::MAX,
                ..cfg
            },
            l
        ),
        Err(DisplayError::Encoding)
    ));
    for (limits, r) in [
        (
            ScreenLimits {
                max_cells: 1919,
                ..l.screen
            },
            R::Cells,
        ),
        (
            ScreenLimits {
                max_raw_bytes: 1919,
                ..l.screen
            },
            R::RawBytes,
        ),
        (
            ScreenLimits {
                max_text_bytes: 1919,
                ..l.screen
            },
            R::TextBytes,
        ),
        (
            ScreenLimits {
                max_work: 1919,
                ..l.screen
            },
            R::Work,
        ),
    ] {
        assert!(
            matches!(DisplayState::new(cfg,DisplayLimits{screen:limits,..l}),Err(DisplayError::Screen(ScreenError::Limit{resource,..})) if resource==r)
        );
    }
    let exact = DisplayLimits {
        screen: ScreenLimits {
            max_cells: 1920,
            max_raw_bytes: 1920,
            max_text_bytes: 1920,
            max_work: 1920,
            ..l.screen
        },
        ..l
    };
    assert!(DisplayState::new(cfg, exact).is_ok());
}

/// Query failures do not change state, and caller budgets only tighten the stored owner's constraints.
#[test]
fn query_limits_are_local_and_owner_limits_cannot_be_enlarged() {
    let l = DisplayLimits::default();
    let state = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        l,
    )
    .unwrap();
    let before = state
        .screen(&l.screen)
        .unwrap()
        .snapshot(&l.screen)
        .unwrap();
    for limits in [
        ScreenLimits {
            max_cells: 0,
            ..l.screen
        },
        ScreenLimits {
            max_raw_bytes: 0,
            ..l.screen
        },
        ScreenLimits {
            max_text_bytes: 0,
            ..l.screen
        },
        ScreenLimits {
            max_work: 0,
            ..l.screen
        },
    ] {
        assert!(state.screen(&limits).is_err());
        assert_eq!(
            state
                .screen(&l.screen)
                .unwrap()
                .snapshot(&l.screen)
                .unwrap()
                .cells(),
            before.cells()
        );
    }
    let tight = DisplayLimits {
        screen: ScreenLimits {
            max_work: 9599,
            ..l.screen
        },
        ..l
    };
    let state = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        tight,
    )
    .unwrap();
    assert!(matches!(
        state.screen(&ScreenLimits {
            max_work: usize::MAX,
            ..l.screen
        }),
        Err(DisplayError::Screen(ScreenError::Limit {
            resource: R::Work,
            limit: 9599
        }))
    ));
}
