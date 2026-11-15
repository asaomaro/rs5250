use ts5250_tn5250::screen::field::Progression;
use ts5250_tn5250::screen::model::NavigationState;
use ts5250_tn5250::screen::{
    attributes::DisplayAttribute,
    error::{ScreenError, ScreenResource as R},
    field::{ContinuedSegment, DbcsType, Ffw, FieldSpec, UnicodeField},
    geometry::Geometry,
    limits::ScreenLimits,
    model::{CellContent as C, CellSpec, Columns, PublicContent as P, RawGlyph, Screen},
};

/// Explicit attribute bytes keep privacy sources independent in each case.
fn attr(raw: u8) -> DisplayAttribute {
    DisplayAttribute::new(raw).unwrap()
}
/// Build a physical slot without inferring width from its character.
fn cell(content: C) -> CellSpec {
    CellSpec {
        content,
        attribute: attr(0x20),
    }
}
/// A glyph carries a tiny owned host encoding even when its semantic scalar is supplementary.
fn glyph(ch: char, columns: Columns) -> CellSpec {
    cell(C::Glyph {
        ch,
        columns,
        raw: RawGlyph::new(&[0xde, 0xad]).unwrap(),
    })
}
/// Native metadata retains no copy of the glyph text.
fn field(start: usize, len: usize, hidden: bool) -> FieldSpec {
    FieldSpec {
        start,
        len,
        ffw: Ffw::new(0),
        attribute: attr(if hidden { 0x27 } else { 0x20 }),
        dbcs: DbcsType::None,
        continued: ContinuedSegment::None,
        progress: Progression::None,
        unicode: None,
        self_check: None,
    }
}
/// Make a checked plane with one physical row for ordinary shape tests.
fn screen(cells: Vec<CellSpec>, fields: Vec<FieldSpec>) -> Result<Screen, ScreenError> {
    let l = ScreenLimits::default();
    Screen::new(
        Geometry::new(1, cells.len().max(1), &l).unwrap(),
        cells,
        fields,
        NavigationState::default(),
        &l,
    )
}

/// Raw input sizes reject invalid buffers before copying and diagnostics retain only length.
#[test]
fn raw_glyph_has_bounded_owned_storage_and_redacted_debug() {
    assert_eq!(RawGlyph::new(&[]), Err(ScreenError::InvalidModel));
    assert_eq!(
        RawGlyph::new(&[1, 2, 3, 4, 5]),
        Err(ScreenError::InvalidModel)
    );
    for len in 1..=4 {
        let raw = RawGlyph::new(&[0xde, 0xad, 0xbe, 0xef][..len]).unwrap();
        assert_eq!(raw.len(), len);
        assert!(!raw.is_empty());
        assert_eq!(format!("{raw:?}"), format!("RawGlyph {{ len: {len} }}"));
    }
}

/// Scalar values, occupancy, and rows are separate units, including a Two spanning a row boundary.
#[test]
fn physical_columns_do_not_guess_unicode_width_and_pairs_can_cross_rows() {
    let l = ScreenLimits::default();
    let g = Geometry::new(2, 2, &l).unwrap();
    let cells = vec![
        glyph('漢', Columns::One),
        glyph('𠀋', Columns::Two),
        cell(C::Trail),
        glyph('A', Columns::One),
    ];
    let s = Screen::new(g, cells, vec![], NavigationState::default(), &l).unwrap();
    let public = s.snapshot(&l).unwrap();
    assert_eq!(s.geometry(), g);
    assert_eq!(public.geometry(), g);
    assert_eq!(
        public.cells()[0].content,
        P::Glyph {
            ch: '漢',
            columns: Columns::One
        }
    );
    assert_eq!(
        public.cells()[1].content,
        P::Glyph {
            ch: '𠀋',
            columns: Columns::Two
        }
    );
    assert_eq!(public.cells()[2].content, P::Trail);
    assert_eq!(
        public.cells()[3].content,
        P::Glyph {
            ch: 'A',
            columns: Columns::One
        }
    );
    let s = screen(vec![glyph('a', Columns::Two), cell(C::Trail)], vec![]).unwrap();
    assert_eq!(
        s.snapshot(&l).unwrap().cells()[0].content,
        P::Glyph {
            ch: 'a',
            columns: Columns::Two
        }
    );
}

/// Invalid structure is rejected rather than repaired into a different raw screen.
#[test]
fn malformed_planes_trails_and_control_domains_are_rejected() {
    for cells in [
        vec![],
        vec![cell(C::Trail)],
        vec![glyph('a', Columns::Two)],
        vec![glyph('a', Columns::Two), glyph('b', Columns::One)],
        vec![glyph('a', Columns::One), cell(C::Trail)],
    ] {
        assert!(matches!(
            screen(cells, vec![]),
            Err(ScreenError::InvalidModel)
        ));
    }
    let l = ScreenLimits::default();
    let g = Geometry::new(1, 2, &l).unwrap();
    assert!(matches!(
        Screen::new(
            g,
            vec![cell(C::Null)],
            vec![],
            NavigationState::default(),
            &l
        ),
        Err(ScreenError::InvalidModel)
    ));
    for byte in 0..=u8::MAX {
        let valid = matches!(byte,0x05..=0x0d|0x16..=0x1c|0x1e);
        let result = screen(vec![cell(C::Control(byte))], vec![]);
        assert_eq!(result.is_ok(), valid, "control {byte:x}");
        if valid {
            assert_eq!(
                result.unwrap().snapshot(&l).unwrap().cells()[0].content,
                P::Control(byte)
            );
        }
    }
    let variants = [C::Null, C::Attribute, C::ShiftOut, C::ShiftIn];
    let p = screen(variants.map(cell).to_vec(), vec![])
        .unwrap()
        .snapshot(&l)
        .unwrap();
    assert_eq!(
        p.cells().iter().map(|c| c.content).collect::<Vec<_>>(),
        [P::Null, P::Attribute, P::ShiftOut, P::ShiftIn]
    );
}

/// All overlapping hidden fields contribute; declaration order and independently supplied input copies survive.
#[test]
fn overlapping_fields_and_cell_privacy_are_unioned_without_reordering() {
    let l = ScreenLimits::default();
    let mut cells = vec![
        glyph('S', Columns::One),
        glyph('E', Columns::One),
        glyph('C', Columns::One),
        cell(C::ShiftOut),
        cell(C::Control(0x1c)),
        cell(C::Attribute),
    ];
    cells[0].attribute = attr(0x2f);
    let fields = vec![field(3, 3, false), field(1, 4, true), field(0, 5, false)];
    let retained = fields.clone();
    let mut external = cells.clone();
    let s = screen(cells, fields).unwrap();
    external[5] = glyph('Z', Columns::One);
    assert_eq!(s.fields(), retained);
    let p = s.snapshot(&l).unwrap();
    assert_eq!(p.fields(), retained);
    for i in 0..5 {
        assert_eq!(p.cells()[i].content, P::Blank);
    }
    assert_eq!(p.cells()[5].content, P::Attribute);
    assert_eq!(
        p.cells()[0].attribute.color(),
        ts5250_tn5250::screen::attributes::Color::Red
    );
}

/// Either half of a physical pair hides both, across row boundaries and unrelated field boundaries.
#[test]
fn two_span_privacy_closure_masks_lead_and_trail_for_every_source() {
    let l = ScreenLimits::default();
    let g = Geometry::new(2, 2, &l).unwrap();
    for hidden_half in [1, 2] {
        for by_field in [false, true] {
            let mut cells = vec![
                cell(C::Null),
                glyph('秘', Columns::Two),
                cell(C::Trail),
                cell(C::Null),
            ];
            let fields = if by_field {
                vec![field(0, 4, false), field(hidden_half, 1, true)]
            } else {
                cells[hidden_half].attribute = attr(0x37);
                vec![]
            };
            let p = Screen::new(g, cells, fields, NavigationState::default(), &l)
                .unwrap()
                .snapshot(&l)
                .unwrap();
            assert_eq!(p.cells()[1].content, P::Blank);
            assert_eq!(p.cells()[2].content, P::Blank);
        }
    }
}

/// Global progress counts only standard-list segments and preserves valid Unicode/DBCS combinations.
#[test]
fn field_validation_and_global_standard_progress_are_checked() {
    let mut fields = vec![
        field(0, 4, false),
        field(0, 4, false),
        field(0, 4, false),
        field(0, 4, false),
    ];
    fields[0].continued = ContinuedSegment::First;
    fields[1].continued = ContinuedSegment::Middle;
    fields[2].continued = ContinuedSegment::Last;
    fields[0].progress = Progression::To(2);
    fields[3].dbcs = DbcsType::Only;
    fields[3].unicode = Some(UnicodeField {
        ccsid: 1200,
        max_return_bytes: Some(8),
    });
    assert!(screen(vec![cell(C::Null); 4], fields.clone()).is_ok());
    fields[0].progress = Progression::To(3);
    assert!(matches!(
        screen(vec![cell(C::Null); 4], fields.clone()),
        Err(ScreenError::InvalidField)
    ));
    fields[0].progress = Progression::To(0);
    assert!(matches!(
        screen(vec![cell(C::Null); 4], fields.clone()),
        Err(ScreenError::InvalidField)
    ));
    fields[0].progress = Progression::None;
    fields[3].len = 3;
    assert!(matches!(
        screen(vec![cell(C::Null); 4], fields),
        Err(ScreenError::InvalidField)
    ));
}

/// Constructor accounting includes implicit host bytes and unmasked UTF8, even when publication hides them.
#[test]
fn constructor_limits_are_exact_and_include_privacy_cache_work() {
    let l = ScreenLimits::default();
    let g = Geometry::new(1, 2, &l).unwrap();
    // Two scalar: raw2/text4, Trail: raw0/text0; field validation/progress/cache scans3, hidden range1.
    // Cells validation2 + mask init2 + closure scan2 + span reads/writes4 + fields3 + hidden range1 =14.
    let cells = vec![glyph('𠀋', Columns::Two), cell(C::Trail)];
    let fields = vec![field(1, 1, true)];
    let exact = ScreenLimits {
        max_cells: 2,
        max_fields: 1,
        max_raw_bytes: 2,
        max_text_bytes: 4,
        max_work: 14,
        ..l
    };
    assert!(
        Screen::new(
            g,
            cells.clone(),
            fields.clone(),
            NavigationState::default(),
            &exact
        )
        .is_ok()
    );
    for r in [R::Cells, R::Fields, R::RawBytes, R::TextBytes, R::Work] {
        let mut low = exact;
        match r {
            R::Cells => low.max_cells -= 1,
            R::Fields => low.max_fields -= 1,
            R::RawBytes => low.max_raw_bytes -= 1,
            R::TextBytes => low.max_text_bytes -= 1,
            R::Work => low.max_work -= 1,
            _ => unreachable!(),
        };
        assert!(
            matches!(Screen::new(g,cells.clone(),fields.clone(), NavigationState::default(),&low),Err(ScreenError::Limit{resource,..}) if resource==r)
        );
    }
    let g = Geometry::new(1, 4, &l).unwrap();
    let cells = vec![
        cell(C::Null),
        cell(C::Attribute),
        cell(C::ShiftIn),
        cell(C::Control(7)),
    ];
    let exact = ScreenLimits {
        max_raw_bytes: 4,
        max_text_bytes: 4,
        max_work: 12,
        ..l
    };
    assert!(Screen::new(g, cells.clone(), vec![], NavigationState::default(), &exact).is_ok());
    assert!(matches!(
        Screen::new(
            g,
            cells,
            vec![],
            NavigationState::default(),
            &ScreenLimits {
                max_raw_bytes: 3,
                ..exact
            }
        ),
        Err(ScreenError::Limit {
            resource: R::RawBytes,
            ..
        })
    ));
    let g = Geometry::new(1, 1, &l).unwrap();
    for r in [R::Cells, R::RawBytes, R::TextBytes, R::Work] {
        let mut z = l;
        match r {
            R::Cells => z.max_cells = 0,
            R::RawBytes => z.max_raw_bytes = 0,
            R::TextBytes => z.max_text_bytes = 0,
            R::Work => z.max_work = 0,
            _ => unreachable!(),
        };
        assert!(
            matches!(Screen::new(g,vec![cell(C::Null)],vec![], NavigationState::default(),&z),Err(ScreenError::Limit{resource,..}) if resource==r)
        );
    }
}

/// Snapshot limits count masked semantic scalars and all emission work before allocating either output.
#[test]
fn snapshot_costs_are_masked_exact_and_failed_calls_leave_screen_unchanged() {
    let l = ScreenLimits::default();
    let s = screen(
        vec![glyph('a', Columns::Two), cell(C::Trail)],
        vec![field(1, 1, true)],
    )
    .unwrap();
    // Hiding the pair creates two spaces, not the original single semantic scalar.
    let exact = ScreenLimits {
        max_cells: 2,
        max_fields: 1,
        max_raw_bytes: 0,
        max_text_bytes: 2,
        max_work: 5,
        ..l
    };
    let expected = s.snapshot(&exact).unwrap();
    for low in [
        ScreenLimits {
            max_cells: 1,
            ..exact
        },
        ScreenLimits {
            max_fields: 0,
            ..exact
        },
        ScreenLimits {
            max_text_bytes: 1,
            ..exact
        },
        ScreenLimits {
            max_work: 4,
            ..exact
        },
    ] {
        assert!(s.snapshot(&low).is_err());
        assert_eq!(s.snapshot(&exact).unwrap().cells(), expected.cells());
    }
    let s = screen(vec![glyph('𠀋', Columns::One)], vec![]).unwrap();
    assert!(
        s.snapshot(&ScreenLimits {
            max_text_bytes: 3,
            ..l
        })
        .is_err()
    );
    assert!(
        s.snapshot(&ScreenLimits {
            max_text_bytes: 4,
            max_work: 2,
            ..l
        })
        .is_ok()
    );
}

/// Every automatic diagnostic layer omits both visible and hidden characters and raw byte contents.
#[test]
fn all_model_debug_is_body_free() {
    for byte in 0..=u8::MAX {
        assert_eq!(format!("{:?}", C::Control(byte)), "Control");
        assert_eq!(format!("{:?}", P::Control(byte)), "Control");
    }
    let secret = glyph('秘', Columns::One);
    let s = screen(vec![secret], vec![]).unwrap();
    let p = s.snapshot(&ScreenLimits::default()).unwrap();
    for text in [
        format!("{secret:?}"),
        format!("{:?}", secret.content),
        format!("{s:?}"),
        format!("{p:?}"),
        format!("{:?}", p.cells()),
        format!("{:?}", p.cells()[0].content),
    ] {
        assert!(!text.contains('秘'));
        assert!(!text.contains("222"));
        assert!(!text.contains("173"));
    }
    let hidden = screen(vec![secret], vec![field(0, 1, true)])
        .unwrap()
        .snapshot(&ScreenLimits::default())
        .unwrap();
    assert_eq!(hidden.cells()[0].content, P::Blank);
}

/// Four physical slots hold one scalar and exactly three continuation slots, even across a row boundary.
#[test]
fn four_column_shapes_privacy_and_exact_work_are_preserved() {
    let l = ScreenLimits::default();
    assert_eq!(
        [
            Columns::One.count(),
            Columns::Two.count(),
            Columns::Four.count()
        ],
        [1, 2, 4]
    );
    let g = Geometry::new(2, 3, &l).unwrap();
    let cells = vec![
        cell(C::Null),
        glyph('𠀋', Columns::Four),
        cell(C::Trail),
        cell(C::Trail),
        cell(C::Trail),
        cell(C::Null),
    ];
    for hidden in 1..=4 {
        for by_field in [false, true] {
            let mut input = cells.clone();
            let fields = if by_field {
                vec![field(0, 6, false), field(hidden, 1, true)]
            } else {
                input[hidden].attribute = attr(0x27);
                vec![]
            };
            let s = Screen::new(g, input, fields, NavigationState::default(), &l).unwrap();
            let public = s.snapshot(&l).unwrap();
            for slot in &public.cells()[1..5] {
                assert_eq!(slot.content, P::Blank);
            }
            assert_eq!(s.text(&l).unwrap(), "      ");
            assert!(!format!("{public:?}").contains('𠀋'));
        }
    }
    let full = vec![
        glyph('𠀋', Columns::Four),
        cell(C::Trail),
        cell(C::Trail),
        cell(C::Trail),
    ];
    let g = Geometry::new(1, 4, &l).unwrap();
    let exact = ScreenLimits {
        max_cells: 4,
        max_raw_bytes: 2,
        max_text_bytes: 4,
        max_work: 20,
        ..l
    };
    let s = Screen::new(g, full.clone(), vec![], NavigationState::default(), &exact).unwrap();
    assert_eq!(
        s.snapshot(&l).unwrap().cells()[0].content,
        P::Glyph {
            ch: '𠀋',
            columns: Columns::Four
        }
    );
    assert!(matches!(
        Screen::new(
            g,
            full.clone(),
            vec![],
            NavigationState::default(),
            &ScreenLimits {
                max_work: 19,
                ..exact
            }
        ),
        Err(ScreenError::Limit {
            resource: R::Work,
            ..
        })
    ));
    for end in 0..3 {
        let mut malformed = full.clone();
        malformed[end + 1] = cell(C::Null);
        assert!(matches!(
            Screen::new(g, malformed, vec![], NavigationState::default(), &l),
            Err(ScreenError::InvalidModel)
        ));
    }
    assert!(matches!(
        screen(full[..3].to_vec(), vec![]),
        Err(ScreenError::InvalidModel)
    ));
    let mut extra = full;
    extra.push(cell(C::Trail));
    assert!(matches!(
        screen(extra, vec![]),
        Err(ScreenError::InvalidModel)
    ));
    let mut end_wrap = vec![
        cell(C::Trail),
        cell(C::Trail),
        cell(C::Trail),
        glyph('𠀋', Columns::Four),
    ];
    assert!(matches!(
        Screen::new(g, end_wrap.clone(), vec![], NavigationState::default(), &l),
        Err(ScreenError::InvalidModel)
    ));
    end_wrap[..3].fill(cell(C::Null));
    assert!(matches!(
        Screen::new(g, end_wrap, vec![], NavigationState::default(), &l),
        Err(ScreenError::InvalidModel)
    ));
}
