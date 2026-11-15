use serde_json::Value;
use ts5250_tn5250::screen::model::NavigationState;
use ts5250_tn5250::screen::{
    attributes::DisplayAttribute,
    error::{ScreenError, ScreenResource as R},
    field::{ContinuedSegment, DbcsType, Ffw, FieldSpec, Progression},
    geometry::Geometry,
    limits::ScreenLimits,
    model::{CellContent as C, CellSpec, Columns, RawGlyph, Screen},
    search::TextMatch,
};

/// Numeric facts are local test data; normal verification does not launch ACS or a generator.
fn facts() -> Value {
    serde_json::from_str(include_str!("data/screen-navigation.json")).unwrap()
}
/// Build typed structure without sentinel characters or inferred physical widths.
fn cell(content: C) -> CellSpec {
    CellSpec {
        content,
        attribute: DisplayAttribute::default(),
    }
}
/// Independent physical occupancy is explicit for every semantic glyph.
fn glyph(ch: char, columns: Columns) -> CellSpec {
    cell(C::Glyph {
        ch,
        columns,
        raw: RawGlyph::new(&[0xc1]).unwrap(),
    })
}
/// Minimal metadata for native reference cases.
fn field(start: usize, len: usize) -> FieldSpec {
    FieldSpec {
        start,
        len,
        input_len: len,
        ffw: Ffw::new(0),
        attribute: DisplayAttribute::default(),
        dbcs: DbcsType::None,
        continued: ContinuedSegment::None,
        progress: Progression::None,
        unicode: None,
        max_return_bytes: None,
        self_check: None,
    }
}
/// Convert numeric observed metadata, never derive expected results from the implementation.
fn layout_fields(data: &Value) -> Vec<FieldSpec> {
    data.as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let mut f = field(
                v["start"].as_u64().unwrap() as usize,
                v["len"].as_u64().unwrap() as usize,
            );
            f.ffw = Ffw::new(v["ffw"].as_u64().unwrap() as u16);
            f.continued = match v["continued"].as_str().unwrap() {
                "none" => ContinuedSegment::None,
                "first" => ContinuedSegment::First,
                "middle" => ContinuedSegment::Middle,
                "last" => ContinuedSegment::Last,
                _ => panic!("unknown segment"),
            };
            f.progress = match v["progress"]["kind"].as_str() {
                None => Progression::None,
                Some("sequential") => Progression::Sequential,
                Some("target") => {
                    Progression::To(v["progress"]["number"].as_u64().unwrap() as usize)
                }
                _ => panic!("unknown progress"),
            };
            f
        })
        .collect()
}
/// Make a screen with exact native cells and declared metadata.
fn build(rows: usize, cols: usize, cells: Vec<CellSpec>, fields: Vec<FieldSpec>) -> Screen {
    build_state(rows, cols, cells, fields, NavigationState::default())
}
/// Explicit navigation state is independent of field declarations, including after clearing the table.
fn build_state(
    rows: usize,
    cols: usize,
    cells: Vec<CellSpec>,
    fields: Vec<FieldSpec>,
    navigation: NavigationState,
) -> Screen {
    let l = ScreenLimits::default();
    Screen::new(
        Geometry::new(rows, cols, &l).unwrap(),
        cells,
        fields,
        navigation,
        &l,
    )
    .unwrap()
}

/// Every retained layout is accepted; selecting an unresolved target produces a bounded typed failure.
#[test]
fn fft_declaration_order_and_progress_match_all_saved_acs_positions() {
    let data = facts();
    let l = ScreenLimits::default();
    let mut accepted = 0;
    let mut checks = 0;
    let mut errors = 0;
    for layout in data["layouts"].as_array().unwrap() {
        let fields = layout_fields(&layout["fields"]);
        let result = Screen::new(
            Geometry::new(24, 80, &l).unwrap(),
            vec![cell(C::Null); 1920],
            fields,
            NavigationState {
                cursor_progress: layout["layout"].as_u64().unwrap() >= 2,
            },
            &l,
        );
        let s = result.unwrap();
        accepted += 1;
        assert_eq!(layout["positions"].as_array().unwrap().len(), 1920);
        for row in layout["positions"].as_array().unwrap() {
            let pos = row[0].as_u64().unwrap() as usize;
            if row[1].as_str() == Some("range_exception") {
                assert_eq!(s.next_input_start(pos, &l), Err(ScreenError::InvalidField));
                errors += 1;
            } else {
                assert_eq!(
                    s.next_input_start(pos, &l).unwrap(),
                    Some(row[1].as_u64().unwrap() as usize),
                    "next layout{} pos{pos}",
                    layout["layout"]
                );
            }
            assert_eq!(
                s.previous_input_start(pos, &l).unwrap(),
                Some(row[2].as_u64().unwrap() as usize),
                "prev layout{} pos{pos}",
                layout["layout"]
            );
            checks += 2;
        }
    }
    assert_eq!(accepted, 8);
    assert_eq!(checks, 30720);
    assert_eq!(errors, 8);
}

/// Pure FFT SO handling is tested separately from the PS dispatcher and its lookbehind exceptions.
#[test]
fn all_shift_modes_match_pure_fft_and_zero_progress_presence() {
    let data = facts();
    let l = ScreenLimits::default();
    let mut checks = 0;
    for layout in data["shift_layouts"].as_array().unwrap() {
        let kind = layout["kind"].as_u64().unwrap() as usize;
        let mut fields = vec![field(9, 6), field(29, 6)];
        fields[0].dbcs = [
            DbcsType::Only,
            DbcsType::Pure,
            DbcsType::Either,
            DbcsType::Open,
        ][kind];
        let mut cells = vec![cell(C::Null); 1920];
        cells[9] = cell(C::ShiftOut);
        cells[14] = cell(C::ShiftIn);
        let s = build(24, 80, cells, fields);
        for row in layout["positions"].as_array().unwrap() {
            let pos = row[0].as_u64().unwrap() as usize;
            assert_eq!(
                s.next_input_start(pos, &l).unwrap(),
                Some(row[1].as_u64().unwrap() as usize)
            );
            assert_eq!(
                s.previous_input_start(pos, &l).unwrap(),
                Some(row[2].as_u64().unwrap() as usize)
            );
            checks += 2;
        }
    }
    assert_eq!(checks, 15360);
    let mut zero = 0;
    for row in data["zero_progress"]["rows"].as_array().unwrap() {
        let reverse = row[0].as_bool().unwrap();
        let index = if reverse { 7 } else { 3 };
        let mut fields = layout_fields(&data["layouts"][index]["fields"]);
        for f in &mut fields {
            f.progress = Progression::None;
        }
        let id = fields.iter().position(|f| f.start == 9).unwrap();
        fields[id].progress = Progression::Sequential;
        let s = build_state(
            24,
            80,
            vec![cell(C::Null); 1920],
            fields,
            NavigationState {
                cursor_progress: row[1].as_bool().unwrap(),
            },
        );
        assert_eq!(
            s.previous_input_start(row[2].as_u64().unwrap() as usize, &l)
                .unwrap(),
            Some(row[3].as_u64().unwrap() as usize)
        );
        zero += 1;
    }
    assert_eq!(zero, 20);
}

/// Saved ACS searches use one-based origins; native matches remain all ordered physical spans.
#[test]
fn all_saved_acs_exact_search_results_match_native_spans() {
    let data = facts();
    let l = ScreenLimits::default();
    let mut cells = vec![cell(C::Null); 1920];
    for (i, ch) in "ababa".chars().enumerate() {
        cells[i] = glyph(ch, Columns::One);
    }
    cells[79] = glyph('X', Columns::One);
    cells[80] = glyph('Y', Columns::One);
    let s = build(24, 80, cells, vec![]);
    let mut checked = 0;
    for row in data["search"]["search"].as_array().unwrap() {
        let matches = s.find_text(row[0].as_str().unwrap(), &l).unwrap();
        let from = row[1].as_u64().unwrap() as usize;
        let found = if row[2] == 1 {
            matches.iter().find(|m| m.start + 1 >= from)
        } else {
            matches.iter().rev().find(|m| m.start < from)
        };
        assert_eq!(
            found.map(|m| m.start + 1).unwrap_or(0),
            row[3].as_u64().unwrap() as usize
        );
        checked += 1;
    }
    assert_eq!(checked, 48);
    let shift = build(
        1,
        3,
        vec![
            cell(C::ShiftOut),
            glyph('a', Columns::One),
            cell(C::ShiftIn),
        ],
        vec![],
    );
    assert_eq!(
        shift.find_text(" ", &l).unwrap(),
        vec![
            TextMatch { start: 0, end: 1 },
            TextMatch { start: 2, end: 3 }
        ]
    );
}

/// Metadata lookup and empty navigation distinguish checked positions from absent fields/IDs.
#[test]
fn metadata_and_navigation_boundaries_are_explicit() {
    let l = ScreenLimits::default();
    let s = build(1, 4, vec![cell(C::Null); 4], vec![field(2, 2), field(1, 3)]);
    assert_eq!(s.field_at(2, &l), Ok(Some(0)));
    assert_eq!(s.field_at(0, &l), Ok(None));
    assert_eq!(s.field(0), Some(&field(2, 2)));
    assert!(s.field(2).is_none());
    for pos in [4, usize::MAX] {
        assert_eq!(s.field_at(pos, &l), Err(ScreenError::InvalidPosition));
        assert_eq!(
            s.next_input_start(pos, &l),
            Err(ScreenError::InvalidPosition)
        );
        assert_eq!(
            s.previous_input_start(pos, &l),
            Err(ScreenError::InvalidPosition)
        );
    }
    let s = build(1, 1, vec![cell(C::Null)], vec![]);
    assert_eq!(s.next_input_start(0, &l), Ok(None));
    assert_eq!(s.previous_input_start(0, &l), Ok(None));
    let mut f = field(0, 1);
    f.ffw = Ffw::new(0x2000);
    let s = build(1, 1, vec![cell(C::Null)], vec![f]);
    assert_eq!(s.next_input_start(0, &l), Ok(None));
    assert_eq!(s.previous_input_start(0, &l), Ok(None));
    let s = build(1, 1, vec![cell(C::ShiftOut)], vec![field(0, 1)]);
    assert_eq!(s.next_input_start(0, &l), Err(ScreenError::InvalidPosition));
}

/// Shared masked semantics preserve row boundaries, typed controls, supplementary scalars and Two spans.
#[test]
fn text_rows_search_and_snapshot_share_privacy_and_physical_units() {
    let l = ScreenLimits::default();
    let mut cells = vec![
        glyph('𠀋', Columns::One),
        glyph('a', Columns::Two),
        cell(C::Trail),
        glyph('秘', Columns::Two),
        cell(C::Trail),
        cell(C::Control(7)),
        cell(C::Control(0x1c)),
        cell(C::Control(0x1e)),
    ];
    cells[4].attribute = DisplayAttribute::new(0x27).unwrap();
    let s = build(2, 4, cells, vec![]);
    assert_eq!(s.text(&l).unwrap(), "𠀋a  \u{7f}*;");
    assert_eq!(s.row_text(0, &l).unwrap(), "𠀋a ");
    assert_eq!(s.row_text(1, &l).unwrap(), " \u{7f}*;");
    assert_eq!(
        s.find_text("𠀋a", &l).unwrap(),
        [TextMatch { start: 0, end: 3 }]
    );
    assert!(s.find_text("秘", &l).unwrap().is_empty());
    assert_eq!(
        s.find_text("  ", &l).unwrap(),
        [TextMatch { start: 3, end: 5 }]
    );
    assert_eq!(s.row_text(2, &l), Err(ScreenError::InvalidPosition));
    let s = build(
        1,
        5,
        "ababa".chars().map(|c| glyph(c, Columns::One)).collect(),
        vec![],
    );
    assert_eq!(
        s.find_text("aba", &l).unwrap(),
        [
            TextMatch { start: 0, end: 3 },
            TextMatch { start: 2, end: 5 }
        ]
    );
    assert_eq!(
        s.find_text("ba", &l).unwrap(),
        [
            TextMatch { start: 1, end: 3 },
            TextMatch { start: 3, end: 5 }
        ]
    );
    assert_eq!(s.find_text("", &l), Err(ScreenError::InvalidQuery));
    assert!(s.find_text("ABa", &l).unwrap().is_empty());
}

/// Separators remain layout metadata even when hidden, and preceding-row CS adds only the permitted left edge.
#[test]
fn separators_use_physical_edges_not_secret_text() {
    let l = ScreenLimits::default();
    let mut cells = vec![cell(C::Null); 6];
    for i in [0, 2, 3, 5] {
        cells[i].attribute = DisplayAttribute::new(0x3f).unwrap();
    }
    let s = build(2, 3, cells.clone(), vec![]);
    assert_eq!(s.column_separators(0, &l).unwrap(), [1, 3]);
    assert_eq!(s.column_separators(1, &l).unwrap(), [0, 1, 3]);
    cells[3].content = C::Attribute;
    let s = build(2, 3, cells, vec![]);
    assert_eq!(s.column_separators(1, &l).unwrap(), [1, 3]);
    assert_eq!(
        s.column_separators(2, &l),
        Err(ScreenError::InvalidPosition)
    );
}

/// Output and auxiliary allocations obey exact bounds and failed reads leave the immutable owner reusable.
#[test]
fn call_limits_cover_text_search_navigation_and_separator_work() {
    let l = ScreenLimits::default();
    let s = build(
        2,
        2,
        vec![
            glyph('𠀋', Columns::One),
            cell(C::Null),
            glyph('a', Columns::One),
            glyph('a', Columns::One),
        ],
        vec![],
    );
    assert_eq!(
        s.row_text(
            1,
            &ScreenLimits {
                max_work: 4,
                max_cells: 2,
                max_text_bytes: 2,
                ..l
            }
        )
        .unwrap(),
        "aa"
    );
    assert!(s.row_text(1, &ScreenLimits { max_work: 3, ..l }).is_err());
    assert!(
        s.text(&ScreenLimits {
            max_text_bytes: 6,
            ..l
        })
        .is_err()
    );
    assert_eq!(
        s.text(&ScreenLimits {
            max_text_bytes: 7,
            max_work: 8,
            ..l
        })
        .unwrap(),
        "𠀋 aa"
    );
    assert!(matches!(
        s.find_text(
            "a",
            &ScreenLimits {
                max_query_bytes: 0,
                ..l
            }
        ),
        Err(ScreenError::Limit {
            resource: R::QueryBytes,
            ..
        })
    ));
    assert!(matches!(
        s.find_text(
            "a",
            &ScreenLimits {
                max_matches: 1,
                ..l
            }
        ),
        Err(ScreenError::Limit {
            resource: R::Matches,
            ..
        })
    ));
    assert!(matches!(
        s.find_text("a", &ScreenLimits { max_work: 54, ..l }),
        Err(ScreenError::Limit {
            resource: R::Work,
            ..
        })
    ));
    assert_eq!(
        s.find_text(
            "a",
            &ScreenLimits {
                max_work: 55,
                max_matches: 2,
                ..l
            }
        )
        .unwrap()
        .len(),
        2
    );
    let s = build(1, 2, vec![cell(C::Null); 2], vec![field(0, 1), field(1, 1)]);
    assert_eq!(
        s.field_at(1, &ScreenLimits { max_work: 2, ..l }),
        Ok(Some(1))
    );
    assert!(s.field_at(1, &ScreenLimits { max_work: 1, ..l }).is_err());
    assert!(
        s.next_input_start(0, &ScreenLimits { max_work: 1, ..l })
            .is_err()
    );
    assert!(
        s.previous_input_start(0, &ScreenLimits { max_work: 1, ..l })
            .is_err()
    );
    assert!(s.field_at(0, &ScreenLimits { max_fields: 1, ..l }).is_err());
    let mut c = cell(C::Null);
    c.attribute = DisplayAttribute::new(0x30).unwrap();
    let s = build(1, 1, vec![c], vec![]);
    assert!(
        s.column_separators(
            0,
            &ScreenLimits {
                max_matches: 0,
                ..l
            }
        )
        .is_err()
    );
    assert_eq!(
        s.column_separators(
            0,
            &ScreenLimits {
                max_work: 4,
                max_matches: 1,
                ..l
            }
        )
        .unwrap(),
        [1]
    );
    assert!(
        s.column_separators(0, &ScreenLimits { max_work: 3, ..l })
            .is_err()
    );
}

/// Real field-table clearing retains the separate progress state even with no remaining progress fields (D8).
#[test]
fn retained_navigation_state_survives_absent_progress_fields() {
    let l = ScreenLimits::default();
    let mut fields = vec![field(9, 4), field(29, 4), field(109, 4), field(189, 4)];
    fields[1].continued = ContinuedSegment::First;
    fields[2].continued = ContinuedSegment::Middle;
    fields[3].continued = ContinuedSegment::Last;
    for (enabled, expected) in [(false, 29), (true, 9)] {
        let state = NavigationState {
            cursor_progress: enabled,
        };
        let s = build_state(24, 80, vec![cell(C::Null); 1920], fields.clone(), state);
        assert_eq!(s.navigation(), state);
        assert_eq!(s.snapshot(&l).unwrap().navigation(), state);
        assert_eq!(s.previous_input_start(109, &l).unwrap(), Some(expected));
    }
}

/// Four-column matches retain physical ends while row text emits the scalar only in the lead row.
#[test]
fn four_column_search_and_row_text_use_the_full_physical_span() {
    let l = ScreenLimits::default();
    let cells = vec![
        glyph('a', Columns::One),
        glyph('𠀋', Columns::Four),
        cell(C::Trail),
        cell(C::Trail),
        cell(C::Trail),
        glyph('b', Columns::One),
    ];
    let s = build(2, 3, cells.clone(), vec![]);
    assert_eq!(s.text(&l).unwrap(), "a𠀋b");
    assert_eq!(s.row_text(0, &l).unwrap(), "a𠀋");
    assert_eq!(s.row_text(1, &l).unwrap(), "b");
    assert_eq!(
        s.find_text("𠀋", &l).unwrap(),
        [TextMatch { start: 1, end: 5 }]
    );
    assert_eq!(
        s.find_text("𠀋b", &l).unwrap(),
        [TextMatch { start: 1, end: 6 }]
    );
    assert_eq!(
        s.find_text("a𠀋", &l).unwrap(),
        [TextMatch { start: 0, end: 5 }]
    );
    let mut cells = cells;
    cells[4].attribute = DisplayAttribute::new(0x3f).unwrap();
    let s = build(2, 3, cells, vec![]);
    assert_eq!(s.text(&l).unwrap(), "a    b");
    assert_eq!(s.row_text(0, &l).unwrap(), "a  ");
    assert_eq!(s.row_text(1, &l).unwrap(), "  b");
    assert!(s.find_text("𠀋", &l).unwrap().is_empty());
    assert_eq!(
        s.find_text("    ", &l).unwrap(),
        [TextMatch { start: 1, end: 5 }]
    );
}

/// Unresolved targets remain queryable metadata; only selecting the target fails, with cumulative bounded work.
#[test]
fn retained_updates_and_unresolved_forward_progress_do_not_corrupt_publication() {
    let l = ScreenLimits::default();
    let mut f = field(0, 1);
    f.ffw = Ffw::new(0x4700);
    f.progress = Progression::To(255);
    let s = build(
        1,
        3,
        vec![glyph('1', Columns::One), cell(C::Null), cell(C::Null)],
        vec![f],
    );
    assert_eq!(s.field(0), Some(&f));
    assert_eq!(s.snapshot(&l).unwrap().fields(), [f]);
    assert_eq!(s.text(&l).unwrap(), "1  ");
    assert_eq!(
        s.next_input_start(0, &ScreenLimits { max_work: 1, ..l }),
        Err(ScreenError::Limit {
            resource: R::Work,
            limit: 1
        })
    );
    assert_eq!(
        s.next_input_start(0, &ScreenLimits { max_work: 2, ..l }),
        Err(ScreenError::InvalidField)
    );
    assert_eq!(s.next_input_start(1, &l), Ok(Some(0)));
    assert_eq!(s.previous_input_start(0, &l), Ok(Some(0)));
    assert_eq!(s.next_input_start(0, &l), Err(ScreenError::InvalidField));
    assert_eq!(s.snapshot(&l).unwrap().fields(), [f]);
    let mut a = field(0, 1);
    a.progress = Progression::To(2);
    let mut b = field(1, 1);
    b.ffw = Ffw::new(0x2000);
    let s = build(1, 3, vec![cell(C::Null); 3], vec![a, b, field(2, 1)]);
    assert_eq!(s.next_input_start(0, &l), Ok(Some(2)));
    assert!(!format!("{s:?}").contains("Glyph"));
}

/// Input lookup ends at the producer's current extent while every declared hidden column stays private.
#[test]
fn current_input_extent_does_not_shrink_declared_privacy() {
    let limits = ScreenLimits::default();
    let mut f = field(0, 8);
    f.input_len = 4;
    f.attribute = DisplayAttribute::new(0x27).unwrap();
    let s = build(1, 8, vec![glyph('秘', Columns::One); 8], vec![f]);
    assert_eq!(s.field_at(3, &limits), Ok(Some(0)));
    assert_eq!(s.field_at(4, &limits), Ok(None));
    assert_eq!(s.field(0).unwrap().len, 8);
    assert_eq!(s.field(0).unwrap().input_len, 4);
    assert_eq!(s.text(&limits).unwrap(), "        ");
    assert!(s.find_text("秘", &limits).unwrap().is_empty());
    assert_eq!(s.snapshot(&limits).unwrap().fields()[0].input_len, 4);
}
