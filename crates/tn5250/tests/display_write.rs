use ts5250_tn5250::{
    datastream::{
        DisplayConfig, DisplayState,
        error::{DisplayError, DisplayResource as D},
        limits::DisplayLimits,
    },
    protocol::gds::{RecordOptions, build_record},
    screen::{
        error::{ScreenError, ScreenResource as R},
        field::{Progression, SelfCheck},
        limits::ScreenLimits,
        model::PublicContent,
    },
    terminal_type::ScreenSize,
};

/// Tests use complete typed GDS records, not a public test-only body application seam.
fn record(body: &[u8]) -> Vec<u8> {
    build_record(2, body, RecordOptions::default()).unwrap()
}
/// Constructor geometry is untouched initial state; explicit CU is still unsupported in this task.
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
/// Compare publication after failure without opening private raw storage.
fn text(state: &DisplayState) -> String {
    state
        .screen(&ScreenLimits::default())
        .unwrap()
        .text(&ScreenLimits::default())
        .unwrap()
}

/// Successful writes retain physical location/attributes while masked outputs never leak field data.
#[test]
fn complete_wtd_applies_attributes_fields_and_consecutive_boundaries() {
    let l = DisplayLimits::default();
    let mut s = state(l);
    let applied = s
        .apply_record(&record(&[4, 17, 0, 0, 0x27, 0xc1, 0x20, 0xc2]))
        .unwrap();
    let public = applied.screen.snapshot(&l.screen).unwrap();
    assert_eq!(public.cells()[0].content, PublicContent::Blank);
    assert_eq!(public.cells()[1].content, PublicContent::Blank);
    assert_eq!(applied.screen.text(&l.screen).unwrap()[..4], *"   B");
    // A short first payload still leaves the next SF at the remembered declared field end.
    let mut s = state(l);
    let a = s
        .apply_record(&record(&[
            4, 17, 0, 0, 29, 64, 0, 32, 0, 4, 193, 29, 64, 0, 32, 0, 2, 194,
        ]))
        .unwrap();
    assert_eq!(
        a.screen
            .fields()
            .iter()
            .map(|f| (f.start, f.len))
            .collect::<Vec<_>>(),
        [(1, 4), (6, 2)]
    );
    // Declared zero is valid on reuse; remembered address zero must not reposition a following SF.
    let mut s = state(l);
    let body = [
        4, 17, 0, 0, 17, 1, 0, 29, 64, 0, 32, 0, 4, 193, 17, 1, 0, 29, 64, 0, 32, 0, 0, 194, 29,
        64, 0, 32, 0, 2, 195,
    ];
    let a = s.apply_record(&record(&body)).unwrap();
    assert_eq!(
        a.screen
            .fields()
            .iter()
            .map(|f| (f.start, f.len))
            .collect::<Vec<_>>(),
        [(0, 4), (2, 2)]
    );
    // A future target is retained metadata; selecting it is an independently bounded reference failure.
    let mut s = state(l);
    let a = s
        .apply_record(&record(&[4, 17, 0, 0, 29, 64, 0, 136, 255, 32, 0, 4, 193]))
        .unwrap();
    assert_eq!(a.screen.fields()[0].progress, Progression::To(255));
    assert!(a.screen.navigation().cursor_progress);
    assert_eq!(
        a.screen.next_input_start(1, &l.screen),
        Err(ScreenError::InvalidField)
    );
}

/// All supported FCW components have native metadata; explicit unsupported controls cannot become ignored success.
#[test]
fn fcw_metadata_and_stage_boundaries_are_explicit() {
    let l = DisplayLimits::default();
    let mut s = state(l);
    let a = s
        .apply_record(&record(&[
            4, 17, 0, 0, 29, 64, 0, 136, 0, 144, 4, 145, 176, 146, 0, 147, 8, 177, 160, 32, 0, 4,
        ]))
        .unwrap();
    let f = &a.screen.fields()[0];
    assert_eq!(f.progress, Progression::Sequential);
    assert_eq!(f.unicode.unwrap().ccsid, 1200);
    assert_eq!(f.max_return_bytes, Some(8));
    assert_eq!(f.self_check, Some(SelfCheck::Mod10));
    let mut independent = state(l);
    let a = independent
        .apply_record(&record(&[4, 17, 0, 0, 29, 64, 0, 146, 0, 147, 8, 32, 0, 4]))
        .unwrap();
    assert_eq!(a.screen.fields()[0].unicode, None);
    assert_eq!(a.screen.fields()[0].max_return_bytes, Some(8));
    let unsupported: Vec<Vec<u8>> = vec![
        vec![4, 17, 0, 0, 18, 6, 129],
        vec![4, 17, 0, 0, 29, 64, 0, 128, 0, 32, 0, 4],
        vec![4, 17, 0, 0, 1, 1, 128],
    ];
    for body in unsupported {
        let before = text(&s);
        assert!(matches!(
            s.apply_record(&record(&body)),
            Err(DisplayError::UnsupportedFeature(_))
        ));
        assert_eq!(text(&s), before);
    }
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 939,
            alternate: ScreenSize::Size24x80,
        },
        l,
    )
    .unwrap();
    let applied = s
        .apply_record(&record(&[4, 17, 0, 0, 29, 64, 0, 130, 0, 32, 0, 4]))
        .unwrap();
    assert_eq!(
        applied.screen.fields()[0].dbcs,
        ts5250_tn5250::screen::field::DbcsType::Only
    );
}

/// Malformed headers, complete-but-truncated operands, invalid positions and unsupported tails roll back the whole call.
#[test]
fn refused_records_preserve_source_state_and_do_not_return_partial_screen() {
    let l = DisplayLimits::default();
    let mut s = state(l);
    s.apply_record(&record(&[4, 17, 0, 0, 193, 194, 195]))
        .unwrap();
    let before = text(&s);
    let malformed = [vec![], vec![0], vec![0; 10]];
    for bytes in malformed {
        assert!(matches!(
            s.apply_record(&bytes),
            Err(DisplayError::MalformedRecord)
        ));
        assert_eq!(text(&s), before);
    }
    for body in [
        vec![4],
        vec![4, 17, 0],
        vec![4, 17, 0, 0, 193, 17, 1],
        vec![4, 17, 0, 0, 193, 16, 0, 4, 194],
        vec![4, 17, 0, 0, 193, 29, 64],
        vec![4, 17, 0, 0, 193, 4, 255],
        vec![4, 17, 0, 0, 21],
    ] {
        let bytes = record(&body);
        let original = bytes.clone();
        assert!(s.apply_record(&bytes).is_err());
        assert_eq!(bytes, original);
        assert_eq!(text(&s), before);
    }
    for body in [
        vec![4, 17, 0, 0, 17, 0, 1],
        vec![4, 17, 0, 0, 17, 1, 0],
        vec![4, 17, 0, 0, 17, 1, 0, 193],
        vec![4, 17, 0, 0, 17, 1, 2, 2, 1, 1, 193],
    ] {
        assert!(matches!(
            s.apply_record(&record(&body)),
            Err(DisplayError::InvalidAddress { .. })
        ));
        assert_eq!(text(&s), before);
    }
    let opts = RecordOptions {
        flag2: 128,
        ..Default::default()
    };
    assert!(matches!(
        s.apply_record(&build_record(2, &[4, 17, 0, 0], opts).unwrap()),
        Err(DisplayError::UnsupportedFeature(_))
    ));
    assert_eq!(text(&s), before);
}

/// Input, command, FCW, field and shared Work limits reject before committing a new screen.
#[test]
fn write_limits_have_exact_boundaries_and_atomic_failures() {
    let l = DisplayLimits::default();
    let bytes = record(&[4, 17, 0, 0, 193]);
    let exact = DisplayLimits {
        max_input_bytes: bytes.len(),
        max_commands: 1,
        screen: ScreenLimits {
            max_work: 13449,
            ..l.screen
        },
        ..l
    };
    let mut s = state(exact);
    assert!(s.apply_record(&bytes).is_ok());
    for limits in [
        DisplayLimits {
            max_input_bytes: bytes.len() - 1,
            ..exact
        },
        DisplayLimits {
            max_commands: 0,
            ..exact
        },
        DisplayLimits {
            screen: ScreenLimits {
                max_work: 13448,
                ..l.screen
            },
            ..exact
        },
    ] {
        let mut s = state(limits);
        let before = text(&s);
        assert!(s.apply_record(&bytes).is_err());
        assert_eq!(text(&s), before);
    }
    let bytes = record(&[4, 17, 0, 0, 29, 64, 0, 136, 1, 177, 160, 32, 0, 4]);
    let mut s = state(DisplayLimits {
        max_field_controls: 2,
        ..l
    });
    assert!(s.apply_record(&bytes).is_ok());
    let mut s = state(DisplayLimits {
        max_field_controls: 1,
        ..l
    });
    assert!(matches!(
        s.apply_record(&bytes),
        Err(DisplayError::Limit {
            resource: D::FieldControls,
            ..
        })
    ));
    assert!(s.screen(&l.screen).unwrap().fields().is_empty());
    let mut s = state(DisplayLimits {
        screen: ScreenLimits {
            max_fields: 0,
            ..l.screen
        },
        ..l
    });
    assert!(matches!(
        s.apply_record(&bytes),
        Err(DisplayError::Screen(ScreenError::Limit {
            resource: R::Fields,
            limit: 0
        }))
    ));
}

/// Every header cut uses the same GDS validity core and returns only the domain's fixed malformed category.
#[test]
fn cut_headers_and_nested_byte_budgets_never_publish_an_accepted_prefix() {
    let l = DisplayLimits::default();
    let full = record(&[4, 17, 0, 0, 193]);
    let mut s = state(l);
    for len in 0..10 {
        let mut cut = full[..len].to_vec();
        if len >= 2 {
            cut[..2].copy_from_slice(&(len as u16).to_be_bytes());
        }
        assert!(matches!(
            s.apply_record(&cut),
            Err(DisplayError::MalformedRecord)
        ));
    }
    let mut wrong_type = full.clone();
    wrong_type[2] = 0;
    wrong_type[3] = 0;
    assert!(matches!(
        s.apply_record(&wrong_type),
        Err(DisplayError::MalformedRecord)
    ));
    assert_eq!(
        ts5250_tn5250::protocol::gds::parse_record(&wrong_type)
            .unwrap_err()
            .to_string(),
        "unexpected GDS type 0x0"
    );
    let mut s = state(DisplayLimits {
        max_commands: 1,
        ..l
    });
    assert!(matches!(
        s.apply_record(&record(&[4, 17, 0, 0, 193, 4, 17, 0, 0, 194])),
        Err(DisplayError::Limit {
            resource: D::Commands,
            limit: 1
        })
    ));
    assert_eq!(text(&s), " ".repeat(1920));
    // A displayed block is UTF8 three bytes even though it occupies one physical/raw cell.
    let bytes = record(&[4, 17, 0, 0, 16, 0, 1, 31]);
    let mut s = state(DisplayLimits {
        screen: ScreenLimits {
            max_text_bytes: 1921,
            ..l.screen
        },
        ..l
    });
    assert!(matches!(
        s.apply_record(&bytes),
        Err(DisplayError::Screen(ScreenError::Limit {
            resource: R::TextBytes,
            ..
        }))
    ));
    assert_eq!(text(&s), " ".repeat(1920));
    let mut s = state(DisplayLimits {
        screen: ScreenLimits {
            max_text_bytes: 1922,
            ..l.screen
        },
        ..l
    });
    assert!(s.apply_record(&bytes).is_ok());
}

fn continued_field(row: u8, col: u8, length: u8, ffw: u8, role: u8) -> [u8; 11] {
    [
        0x11,
        row,
        col - 1,
        0x1d,
        ffw,
        0,
        0x86,
        role,
        0x20,
        0,
        length,
    ]
}

#[test]
fn continued_fields_keep_ownership_across_records_and_regular_fields() {
    use ts5250_tn5250::screen::field::ContinuedSegment;

    let limits = DisplayLimits::default();
    for (ccsid, alternate, clear, cols, row, col) in [
        (37, ScreenSize::Size24x80, &[4, 0x40][..], 80, 5, 10),
        (939, ScreenSize::Size27x132, &[4, 0x20, 0][..], 132, 6, 11),
    ] {
        let mut display = DisplayState::new(DisplayConfig { ccsid, alternate }, limits).unwrap();
        display.apply_record(&record(clear)).unwrap();
        let first = continued_field(row, col, 4, 0x48, 1);
        let record_head = &[4, 0x11, 0, 0][..];
        display
            .apply_record(&record(&[record_head, &first].concat()))
            .unwrap();
        let independent = [0x11, row + 1, col - 1, 0x1d, 0x40, 0, 0x20, 0, 6];
        let middle = continued_field(row + 2, col, 4, 0x40, 3);
        display
            .apply_record(&record(&[record_head, &independent, &middle].concat()))
            .unwrap();
        let last = continued_field(row + 3, col, 5, 0x40, 2);
        let applied = display
            .apply_record(&record(&[record_head, &last].concat()))
            .unwrap();
        assert!(applied.effects.is_empty());
        let fields = applied.screen.fields();
        let at = (usize::from(row) - 1) * cols + usize::from(col) - 1;
        assert_eq!(
            fields
                .iter()
                .map(|field| (field.start, field.len, field.continued, field.ffw.raw()))
                .collect::<Vec<_>>(),
            [
                (at, 4, ContinuedSegment::First, 0x4800),
                (at + cols, 6, ContinuedSegment::None, 0x4000),
                (at + 2 * cols, 4, ContinuedSegment::Middle, 0x4800),
                (at + 3 * cols, 5, ContinuedSegment::Last, 0x4800),
            ]
        );
        let reused = continued_field(row + 2, col, 9, 0x40, 1);
        let applied = display
            .apply_record(&record(&[record_head, &reused].concat()))
            .unwrap();
        let middle = applied.screen.fields()[2];
        assert_eq!(
            (middle.len, middle.continued, middle.ffw.raw()),
            (4, ContinuedSegment::Middle, 0x4000)
        );
    }
}

#[test]
fn illegal_continued_fields_send_sense_without_rolling_back_prior_orders() {
    use ts5250_tn5250::{
        datastream::effects::Effect, protocol::gds::build_negative_response,
        screen::field::ContinuedSegment,
    };
    let prefix = &[4, 0x11, 0, 0, 0xc1][..];
    for (role, col) in [(3, 10), (2, 10), (4, 10), (1, 79)] {
        let mut display = state(DisplayLimits::default());
        let bad = continued_field(5, col, 4, 0x40, role);
        let applied = display
            .apply_record(&record(&[prefix, &bad, &[0xe9]].concat()))
            .unwrap();
        let sense = build_negative_response(0x10050125).unwrap();
        assert!(
            matches!(&applied.effects[..], [Effect::SendRecord(payload)] if payload.as_slice() == sense)
        );
        assert!(applied.screen.fields().is_empty());
        assert!(text(&display).starts_with('A'));
        assert!(!text(&display).contains('Z'));
    }
    let mut display = state(DisplayLimits::default());
    let first = continued_field(5, 10, 4, 0x40, 1);
    let duplicate = continued_field(6, 10, 4, 0x40, 1);
    let applied = display
        .apply_record(&record(&[prefix, &first, &duplicate].concat()))
        .unwrap();
    assert_eq!(applied.screen.fields().len(), 1);
    assert_eq!(
        applied.screen.fields()[0].continued,
        ContinuedSegment::First
    );
    assert!(
        matches!(&applied.effects[..], [Effect::SendRecord(payload)] if payload.as_slice() == build_negative_response(0x10050125).unwrap())
    );
}

#[test]
fn clearing_an_incomplete_continued_definition_keeps_the_pending_fft_state() {
    use ts5250_tn5250::{datastream::effects::Effect, protocol::gds::build_negative_response};
    for clear in [&[4, 0x50][..], &[4, 0x40], &[4, 0x11, 0, 0, 1, 1, 0]] {
        for complete in [false, true] {
            let mut display = state(DisplayLimits::default());
            let first = continued_field(5, 10, 4, 0x40, 1);
            let last = continued_field(8, 10, 4, 0x40, 2);
            let body = [
                &[4, 0x11, 0, 0][..],
                &first,
                if complete { &last[..] } else { &[] },
            ]
            .concat();
            display.apply_record(&record(&body)).unwrap();
            let cleared = display.apply_record(&record(clear)).unwrap();
            assert!(cleared.screen.fields().is_empty());
            let later = continued_field(11, 10, 4, 0x40, 1);
            let result = display
                .apply_record(&record(&[&[4, 0x11, 0, 0][..], &later].concat()))
                .unwrap();
            if complete {
                assert_eq!(result.screen.fields().len(), 1);
                assert!(result.effects.is_empty());
            } else {
                assert!(result.screen.fields().is_empty());
                assert!(
                    matches!(&result.effects[..], [Effect::SendRecord(payload)] if payload.as_slice() == build_negative_response(0x10050125).unwrap())
                );
            }
        }
    }
}
