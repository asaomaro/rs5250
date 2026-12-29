//! Media sent over HTTP is derived only from the already masked native screen.

use serde::Serialize;
use ts5250_tn5250::{
    datastream::input::FieldInputInfo,
    screen::{
        attributes::DisplayAttribute,
        error::ScreenError,
        field::{ContinuedSegment, DbcsType, FieldSpec, Progression, SelfCheck, Shift},
        grid::GridDirection,
        limits::ScreenLimits,
        model::{Columns, PublicCell, PublicContent, Screen},
        scrollbar::{ScreenScrollbar, ScrollbarAxis, ScrollbarPaint},
        selection::SelectionKind,
        window::WindowLabel,
    },
    session::conversation::{DisplayUpdate, Indicators},
};

#[derive(Serialize)]
pub(super) struct ErrorArea {
    pub row: u16,
    pub start_col: u16,
    pub width: u16,
}

#[derive(Serialize)]
pub(super) struct View {
    version: String,
    ccsid: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub katakana_variant: Option<String>,
    pub reserved_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_area: Option<ErrorArea>,
    rows: usize,
    cols: usize,
    cells: Vec<Cell>,
    cell_kinds: Vec<&'static str>,
    raw_bytes: Vec<Option<u8>>,
    fields: Vec<FieldMetadata>,
    grid: Vec<Edge>,
    windows: Vec<Window>,
    selections: Vec<Selection>,
    scrollbars: Vec<Bar>,
    scrollbar_glyphs: Vec<(usize, &'static str, &'static str)>,
    cursor: Option<usize>,
    caret_position: usize,
    home: usize,
    cursor_input_only: bool,
    command_attention: Vec<usize>,
    input_masked: bool,
    locked: bool,
    insert: bool,
    sysreq: bool,
    error_message: bool,
    message_waiting: bool,
    alarm_count: u64,
    pub has_mouse_definitions: bool,
    pub cleared: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restored: bool,
}

#[derive(Serialize)]
struct Cell(Option<char>, usize, u8, u8);

/// Vue needs field geometry and restrictions, but never a second copy of field contents.
#[derive(Serialize)]
struct FieldMetadata {
    start: usize,
    length: usize,
    input_length: usize,
    character_mode: &'static str,
    bypass: bool,
    hidden: bool,
    modified: bool,
    word_wrap: bool,
    either_active: bool,
    exit_ready: bool,
    dup_enabled: bool,
    auto_enter: bool,
    field_exit_required: bool,
    requires_field_exit: bool,
    adjust: Option<&'static str>,
    monocase: bool,
    mandatory_enter: bool,
    dbcs: &'static str,
    dbcs_content: bool,
    continued: Option<&'static str>,
    progression: Option<usize>,
    sequential_progression: bool,
    unicode_ccsid: Option<u16>,
    maximum_return_bytes: Option<u16>,
    self_check: Option<&'static str>,
}

impl FieldMetadata {
    fn new(field: &FieldSpec, input: &FieldInputInfo, dbcs_content: bool) -> Self {
        let flags = field.ffw;
        Self {
            start: field.start,
            length: field.len,
            input_length: field.input_len,
            character_mode: match flags.shift() {
                Shift::Alpha => "alpha",
                Shift::AlphaOnly => "alpha_only",
                Shift::NumericShift => "numeric_shift",
                Shift::NumericOnly => "numeric_only",
                Shift::Katakana => "katakana",
                Shift::DigitsOnly => "digits_only",
                Shift::Io => "inhibited",
                Shift::SignedNumeric => "signed_numeric",
            },
            bypass: flags.bypass(),
            hidden: field.attribute.non_display(),
            modified: flags.modified(),
            word_wrap: input.word_wrap,
            either_active: input.either_active,
            exit_ready: input.exit_ready,
            dup_enabled: flags.dup_enabled(),
            auto_enter: flags.auto_enter(),
            field_exit_required: flags.field_exit_required(),
            requires_field_exit: flags.requires_exit(),
            adjust: if flags.mandatory_fill() {
                Some("mandatory_fill")
            } else if flags.right_adjust_zero_fill() {
                Some("right_zero")
            } else if flags.right_adjust_blank_fill() {
                Some("right_blank")
            } else {
                None
            },
            monocase: flags.monocase(),
            mandatory_enter: flags.mandatory_enter(),
            dbcs: match field.dbcs {
                DbcsType::None => "none",
                DbcsType::Only => "only",
                DbcsType::Pure => "pure",
                DbcsType::Either => "either",
                DbcsType::Open => "open",
            },
            dbcs_content,
            continued: match field.continued {
                ContinuedSegment::None => None,
                ContinuedSegment::First => Some("first"),
                ContinuedSegment::Middle => Some("middle"),
                ContinuedSegment::Last => Some("last"),
            },
            // Keep the native progression declaration instead of inventing browser tab links.
            progression: match field.progress {
                Progression::To(target) => Some(target),
                _ => None,
            },
            sequential_progression: field.progress == Progression::Sequential,
            unicode_ccsid: field.unicode.map(|unicode| unicode.ccsid),
            maximum_return_bytes: field.max_return_bytes,
            self_check: field.self_check.map(|check| match check {
                SelfCheck::Mod10 => "mod10",
                SelfCheck::Mod11 => "mod11",
            }),
        }
    }
}

/// Classify only the sanitized public content, so hidden cell kinds cannot reveal original bytes.
fn cell_kind(cell: &PublicCell) -> &'static str {
    match cell.content {
        PublicContent::Blank => "masked",
        PublicContent::Null => "null",
        PublicContent::Glyph { columns, .. } if columns.count() == 2 => "wide",
        PublicContent::Glyph { .. } => "glyph",
        PublicContent::Trail => "trail",
        PublicContent::Attribute => "attribute",
        PublicContent::ShiftOut => "shift_out",
        PublicContent::ShiftIn => "shift_in",
        PublicContent::Control(0x1f) => "unmappable",
        PublicContent::Control(_) => "control",
    }
}

impl From<&PublicCell> for Cell {
    fn from(cell: &PublicCell) -> Self {
        let width = match cell.content {
            PublicContent::Glyph { columns, .. } => columns.count(),
            PublicContent::Trail => 0,
            _ => 1,
        };
        if matches!(cell.content, PublicContent::Attribute) {
            // Attribute marker cells occupy a blank display position; their visual
            // attributes (underline/reverse/blink/column separator) apply starting
            // from the following cell, not on the marker cell itself.
            return Self(cell.content.semantic(), width, 0, 0);
        }
        let a = cell.attribute;
        let style = u8::from(a.reverse())
            | (u8::from(a.underline()) << 1)
            | (u8::from(a.blink()) << 2)
            | (u8::from(a.column_separator()) << 3);
        Self(cell.content.semantic(), width, a.color() as u8, style)
    }
}

/// Derive the sanitized SBCS EBCDIC byte for visible cells so the browser can
/// distinguish `0x40` spaces from `0x00` NULs and toggle Kana/Latin display.
/// Masked cells always return `None` to avoid leaking hidden content.
fn raw_byte(ccsid: u32, cell: &PublicCell) -> Option<u8> {
    match cell.content {
        PublicContent::Blank => None,
        PublicContent::Null => Some(0x00),
        PublicContent::Attribute => Some(cell.attribute.raw()),
        PublicContent::ShiftOut => Some(0x0e),
        PublicContent::ShiftIn => Some(0x0f),
        PublicContent::Control(byte) => Some(byte),
        PublicContent::Glyph {
            ch,
            columns: Columns::One,
        } => encode_sbcs(ccsid, ch),
        PublicContent::Glyph { .. } | PublicContent::Trail => None,
    }
}

fn encode_sbcs(ccsid: u32, ch: char) -> Option<u8> {
    let table: &[u8] = match ccsid {
        37 => include_bytes!("../../../ebcdic/src/data/ibm37-sbcs-encode.bin"),
        273 => include_bytes!("../../../ebcdic/src/data/ibm273-sbcs-encode.bin"),
        930 | 5026 => include_bytes!("../../../ebcdic/src/data/ibm930-sbcs-encode.bin"),
        939 | 931 | 5035 => include_bytes!("../../../ebcdic/src/data/ibm939-sbcs-encode.bin"),
        1399 => include_bytes!("../../../ebcdic/src/data/ibm1399-sbcs-encode.bin"),
        _ => return (ch == ' ').then_some(0x40),
    };
    let key = u32::from(ch);
    let mut low = 0usize;
    let mut high = table.len() / 8;
    while low < high {
        let mid = low + (high - low) / 2;
        let offset = mid * 8;
        let stored = u32::from_le_bytes(table[offset..offset + 4].try_into().ok()?);
        match stored.cmp(&key) {
            std::cmp::Ordering::Less => low = mid + 1,
            std::cmp::Ordering::Greater => high = mid,
            std::cmp::Ordering::Equal => {
                let value = u32::from_le_bytes(table[offset + 4..offset + 8].try_into().ok()?);
                return u8::try_from(value).ok();
            }
        }
    }
    None
}

#[derive(Serialize)]
struct Edge(usize, &'static str, Option<(u8, u8)>);

/// Matches `DEFAULT_BORDER` in `ts5250_tn5250::datastream::window`.
const DEFAULT_WINDOW_BORDER: [u16; 10] = [58, 3147, 4939, 2891, 4730, 4218, 2682, 4427, 3450, 32];

#[derive(Serialize)]
struct WindowBorder {
    cba: u8,
    outer_attr: u16,
    inner_attr: u16,
    chars: [u16; 8],
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<u8>,
}

#[derive(Serialize)]
struct Window {
    origin: usize,
    width: u8,
    depth: u8,
    active: bool,
    cursor_restricted: bool,
    pull_down: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    border: Option<WindowBorder>,
    title: Option<(usize, u16)>,
    footer: Option<(usize, u16)>,
}

#[derive(Serialize)]
struct Selection {
    origin: usize,
    kind: &'static str,
    field_type: &'static str,
    choices: Vec<Choice>,
    bar: Option<Bar>,
}

#[derive(Serialize)]
struct Choice {
    origin: usize,
    text_start: usize,
    text_length: u16,
    available: bool,
    cursorable: bool,
    selected: bool,
    focused: bool,
}

#[derive(Serialize)]
struct Bar {
    axis: &'static str,
    total: u32,
    first: u32,
    thumb_offset: u8,
    thumb_length: u8,
    moves_cursor: bool,
    cells: Vec<Option<BarCell>>,
}

#[derive(Serialize)]
struct BarCell {
    at: usize,
    click: bool,
    drag: bool,
}

impl Bar {
    fn project(screen: &Screen, bar: ScreenScrollbar) -> Self {
        Self {
            axis: match bar.axis {
                ScrollbarAxis::Vertical => "vertical",
                ScrollbarAxis::Horizontal => "horizontal",
            },
            total: bar.total,
            first: bar.first,
            thumb_offset: bar.thumb_offset,
            thumb_length: bar.thumb_length,
            moves_cursor: bar.moves_cursor,
            cells: (0..usize::from(bar.span))
                .map(|offset| {
                    let cell = screen.scrollbar_cell(bar, offset)?;
                    Some(BarCell {
                        at: cell.at,
                        click: cell.can_click,
                        drag: cell.can_drag,
                    })
                })
                .collect(),
        }
    }
}

impl View {
    /// Geometry, metadata and effective attributes must come from the same native publication.
    pub(super) fn project(
        display: &DisplayUpdate,
        version: String,
        indicators: Indicators,
    ) -> Result<Self, ScreenError> {
        let screen = display.screen.snapshot(&ScreenLimits::default())?;
        let geometry = screen.geometry();
        let cells = screen.cells().iter().map(Cell::from).collect();
        let cell_kinds = screen.cells().iter().map(cell_kind).collect();
        let raw_bytes = screen
            .cells()
            .iter()
            .map(|cell| raw_byte(display.ccsid, cell))
            .collect();
        if screen.fields().len() != display.input_fields.len()
            || screen
                .fields()
                .iter()
                .zip(display.input_fields.iter())
                .any(|(field, input)| field.start != input.start || field.len != input.length)
        {
            return Err(ScreenError::InvalidModel);
        }
        let fields = screen
            .fields()
            .iter()
            .zip(display.input_fields.iter())
            .map(|(field, input)| {
                let dbcs_content = field.dbcs == DbcsType::None
                    && screen
                        .cells()
                        .get(field.start..field.start + field.len)
                        .is_some_and(|slice| {
                            slice.iter().any(|cell| {
                                matches!(
                                    cell.content,
                                    PublicContent::ShiftOut
                                        | PublicContent::ShiftIn
                                        | PublicContent::Trail
                                        | PublicContent::Glyph {
                                            columns: Columns::Two,
                                            ..
                                        }
                                )
                            })
                        });
                FieldMetadata::new(field, input, dbcs_content)
            })
            .collect();
        let grid = screen
            .grid_edges()
            .map(|edge| {
                let side = match edge.side {
                    GridDirection::Top => "top",
                    GridDirection::Bottom => "bottom",
                    GridDirection::Left => "left",
                    GridDirection::Right => "right",
                };
                Edge(
                    edge.cell,
                    side,
                    edge.stroke.map(|s| (s.color, s.line_style)),
                )
            })
            .collect();
        let label = |label: WindowLabel| (label.start, label.length);
        let windows = screen
            .windows()
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let color = u8::try_from(w.border[0])
                    .ok()
                    .and_then(|raw| DisplayAttribute::new(raw).ok())
                    .map(|attr| attr.color() as u8);
                Window {
                    origin: w.origin,
                    width: w.width,
                    depth: w.depth,
                    active: screen.active_window() == Some(i),
                    cursor_restricted: w.cursor_restricted,
                    pull_down: w.pull_down,
                    border: (w.border != DEFAULT_WINDOW_BORDER).then(|| WindowBorder {
                        cba: w.border[0] as u8,
                        outer_attr: w.border[0],
                        inner_attr: w.border[9],
                        chars: [
                            w.border[1],
                            w.border[2],
                            w.border[3],
                            w.border[4],
                            w.border[5],
                            w.border[6],
                            w.border[7],
                            w.border[8],
                        ],
                        color,
                    }),
                    title: w.title.map(label),
                    footer: w.footer.map(label),
                }
            })
            .collect();
        let focus = screen.selection_focus();
        let selections = screen
            .selections()
            .iter()
            .enumerate()
            .map(|(field, s)| {
                let kind = match s.kind {
                    SelectionKind::SingleChoice => "single",
                    SelectionKind::MultipleChoice => "multiple",
                    SelectionKind::MenuBar => "menu",
                    SelectionKind::PushButtons => "button",
                };
                Selection {
                    origin: s.origin,
                    kind,
                    field_type: kind,
                    choices: s
                        .choices
                        .iter()
                        .enumerate()
                        .map(|(choice, c)| Choice {
                            origin: c.origin,
                            text_start: c.text_start,
                            text_length: c.text_length,
                            available: c.available,
                            cursorable: c.cursorable,
                            selected: c.selected,
                            focused: focus.is_some_and(|f| f.field == field && f.choice == choice),
                        })
                        .collect(),
                    bar: s.scrollbar.map(|b| Bar::project(&display.screen, b.into())),
                }
            })
            .collect();
        let scrollbars = screen
            .scrollbars()
            .iter()
            .map(|&b| Bar::project(&display.screen, b))
            .collect();
        let scrollbar_glyphs = (0..geometry.len())
            .filter_map(|at| {
                let glyph = display.screen.scrollbar_glyph_at(at)?;
                let axis = match glyph.axis {
                    ScrollbarAxis::Vertical => "vertical",
                    ScrollbarAxis::Horizontal => "horizontal",
                };
                let paint = match glyph.paint {
                    ScrollbarPaint::Previous => "previous",
                    ScrollbarPaint::Track => "track",
                    ScrollbarPaint::Thumb => "thumb",
                    ScrollbarPaint::Next => "next",
                };
                Some((at, axis, paint))
            })
            .collect();
        let status = display.status;
        let error_area = indicators.error_message.then(|| {
            let row = usize::from(screen.message_row())
                .saturating_sub(1)
                .min(geometry.rows().saturating_sub(1)) as u16;
            let (start_col, width) = match screen.error_cols() {
                Some((first, last))
                    if first >= 1 && last >= first && usize::from(last) <= geometry.cols() =>
                {
                    (first - 1, last - first + 1)
                }
                _ => (0, geometry.cols() as u16),
            };
            ErrorArea {
                row,
                start_col,
                width,
            }
        });
        Ok(Self {
            version,
            ccsid: display.ccsid,
            katakana_variant: None,
            reserved_by: None,
            error_area,
            rows: geometry.rows(),
            cols: geometry.cols(),
            cells,
            cell_kinds,
            raw_bytes,
            fields,
            grid,
            windows,
            selections,
            scrollbars,
            scrollbar_glyphs,
            cursor: status.cursor_visible.then_some(status.cursor),
            caret_position: status.cursor,
            home: status.home,
            cursor_input_only: status.cursor_input_only,
            command_attention: status
                .command_attention
                .iter()
                .enumerate()
                .filter_map(|(i, &active)| active.then_some(i + 1))
                .collect(),
            input_masked: display.screen.is_hidden_at(status.cursor).unwrap_or(true),
            locked: status.locked,
            insert: status.insert,
            sysreq: status.sysreq,
            error_message: indicators.error_message,
            message_waiting: indicators.message_waiting,
            alarm_count: indicators.alarm_count,
            has_mouse_definitions: screen.has_mouse_definitions(),
            cleared: screen.cleared(),
            restored: screen.restored(),
        })
    }
}

#[cfg(test)]
mod vue_metadata_tests {
    use super::*;
    use ts5250_tn5250::screen::{
        attributes::DisplayAttribute,
        field::{Ffw, UnicodeField},
        geometry::Geometry,
        model::{CellContent, CellSpec, Columns, NavigationState, RawGlyph},
    };

    fn field() -> FieldSpec {
        FieldSpec {
            start: 3,
            len: 2,
            input_len: 2,
            ffw: Ffw::new(0x5708),
            attribute: DisplayAttribute::new(0x27).unwrap(),
            dbcs: DbcsType::Open,
            continued: ContinuedSegment::First,
            progress: Progression::To(2),
            unicode: Some(UnicodeField { ccsid: 1200 }),
            max_return_bytes: Some(12),
            self_check: Some(SelfCheck::Mod11),
        }
    }

    fn input() -> FieldInputInfo {
        FieldInputInfo {
            start: 3,
            length: 2,
            word_wrap: true,
            either_active: true,
            exit_ready: false,
        }
    }

    #[test]
    fn field_metadata_is_layout_and_restrictions_without_a_value_channel() {
        let value = serde_json::to_value(FieldMetadata::new(&field(), &input(), false)).unwrap();
        assert_eq!(value["start"], 3);
        assert_eq!(value["length"], 2);
        assert_eq!(value["character_mode"], "signed_numeric");
        assert_eq!(value["hidden"], true);
        assert_eq!(value["word_wrap"], true);
        assert_eq!(value["either_active"], true);
        assert_eq!(value["exit_ready"], false);
        assert_eq!(value["dup_enabled"], true);
        assert_eq!(value["mandatory_enter"], true);
        assert_eq!(value["field_exit_required"], false);
        assert_eq!(value["requires_field_exit"], true);
        assert_eq!(value["dbcs"], "open");
        assert_eq!(value["continued"], "first");
        assert_eq!(value["progression"], 2);
        assert_eq!(value["unicode_ccsid"], 1200);
        assert_eq!(value["self_check"], "mod11");
        assert!(value.get("value").is_none());
        assert!(value.get("raw").is_none());
    }

    #[test]
    fn hidden_native_content_is_masked_before_cell_kind_and_text_projection() {
        let limits = ScreenLimits::default();
        let geometry = Geometry::new(2, 8, &limits).unwrap();
        let mut cells = vec![
            CellSpec {
                content: CellContent::Null,
                attribute: DisplayAttribute::default(),
            };
            geometry.len()
        ];
        cells[3].content = CellContent::Glyph {
            ch: 'Z',
            columns: Columns::One,
            raw: RawGlyph::new(&[0xe9]).unwrap(),
        };
        let screen = Screen::new(
            geometry,
            cells,
            vec![field()],
            NavigationState::default(),
            &limits,
        )
        .unwrap();
        let public = screen.snapshot(&limits).unwrap();
        assert_eq!(cell_kind(&public.cells()[3]), "masked");
        assert_eq!(cell_kind(&public.cells()[4]), "masked");
        let cell = serde_json::to_value(Cell::from(&public.cells()[3])).unwrap();
        assert_eq!(cell[0], " ");
        assert!(!serde_json::to_string(&cell).unwrap().contains('Z'));
        assert_eq!(cell_kind(&public.cells()[2]), "null");
    }

    #[test]
    fn progression_none_is_distinct_from_sequential() {
        let mut f = field();
        f.progress = Progression::None;
        let none = serde_json::to_value(FieldMetadata::new(&f, &input(), false)).unwrap();
        f.progress = Progression::Sequential;
        let sequential = serde_json::to_value(FieldMetadata::new(&f, &input(), false)).unwrap();
        assert_eq!(none["progression"], serde_json::Value::Null);
        assert_eq!(sequential["progression"], serde_json::Value::Null);
        assert_eq!(none["sequential_progression"], false);
        assert_eq!(sequential["sequential_progression"], true);
    }

    #[test]
    fn view_projects_soh_message_row_wecw_error_area_and_mouse_flag() {
        use ts5250_tn5250::{
            datastream::{DisplayConfig, DisplayState, limits::DisplayLimits},
            protocol::gds::{RecordOptions, build_record},
            terminal_type::ScreenSize,
        };

        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        // SOH with error_row = 20, then WECW (0x22) cols 5..=7 with "ERR"
        let body = [
            0x04, 0x40, // Clear Unit
            0x04, 0x11, 0x00, 0x00, // WTD
            0x01, 0x04, 0x00, 0x00, 0x00, 0x14, // SOH: len=4, data[3]=error_row=20
            0x04, 0x22, 0x05, 0x07, 0xc5, 0xd9, 0xd9, // WECW first=5, last=7, "ERR"
        ];
        let wire = build_record(2, &body, RecordOptions::default()).unwrap();
        let applied = state.apply_record(&wire).unwrap();
        let update = DisplayUpdate {
            version: None,
            screen: applied.screen,
            status: applied.status,
            input_fields: state.input_fields().collect(),
            ccsid: 37,
            progress: applied.progress,
            aid: applied.aid,
        };
        let view = View::project(
            &update,
            "1".to_owned(),
            Indicators {
                alarm_count: 0,
                message_waiting: false,
                error_message: true,
            },
        )
        .unwrap();
        let area = view.error_area.expect("error_area should be populated");
        assert_eq!(area.row, 19);
        assert_eq!(area.start_col, 4);
        assert_eq!(area.width, 3);
        assert!(!view.has_mouse_definitions);
        assert!(!view.cleared);
    }

    #[test]
    fn view_projects_cleared_across_clear_unit_and_overlay_write() {
        use ts5250_tn5250::{
            datastream::{DisplayConfig, DisplayState, limits::DisplayLimits},
            protocol::gds::{RecordOptions, build_record},
            terminal_type::ScreenSize,
        };

        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size27x132,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let indicators = Indicators {
            alarm_count: 0,
            message_waiting: false,
            error_message: false,
        };

        // Record 1: Clear Unit + WTD -> cleared = true
        let clear_wtd = build_record(
            2,
            &[0x04, 0x40, 0x04, 0x11, 0x00, 0x00, 0xc1],
            RecordOptions::default(),
        )
        .unwrap();
        let applied = state.apply_record(&clear_wtd).unwrap();
        assert!(applied.screen.cleared());
        let update = DisplayUpdate {
            version: None,
            screen: applied.screen,
            status: applied.status,
            input_fields: state.input_fields().collect(),
            ccsid: 37,
            progress: applied.progress,
            aid: applied.aid,
        };
        let view = View::project(&update, "1".to_owned(), indicators).unwrap();
        assert!(view.cleared);

        // Record 2: WTD without Clear Unit (overlay) -> cleared = false
        let overlay = build_record(
            2,
            &[0x04, 0x11, 0x00, 0x00, 0xc2],
            RecordOptions::default(),
        )
        .unwrap();
        let applied = state.apply_record(&overlay).unwrap();
        assert!(!applied.screen.cleared());
        let update = DisplayUpdate {
            version: None,
            screen: applied.screen,
            status: applied.status,
            input_fields: state.input_fields().collect(),
            ccsid: 37,
            progress: applied.progress,
            aid: applied.aid,
        };
        let view = View::project(&update, "2".to_owned(), indicators).unwrap();
        assert!(!view.cleared);

        // Record 3: Clear Unit Alternate + WTD -> cleared = true
        let clear_alt = build_record(
            2,
            &[0x04, 0x20, 0x00, 0x04, 0x11, 0x00, 0x00, 0xc3],
            RecordOptions::default(),
        )
        .unwrap();
        let applied = state.apply_record(&clear_alt).unwrap();
        assert!(applied.screen.cleared());
        let update = DisplayUpdate {
            version: None,
            screen: applied.screen,
            status: applied.status,
            input_fields: state.input_fields().collect(),
            ccsid: 37,
            progress: applied.progress,
            aid: applied.aid,
        };
        let view = View::project(&update, "3".to_owned(), indicators).unwrap();
        assert!(view.cleared);
        assert!(!view.restored);
        assert!(serde_json::to_value(&view).unwrap().get("restored").is_none());
    }

    #[test]
    fn view_projects_restored_on_restore_screen_and_clears_flags_on_write_and_input() {
        use ts5250_tn5250::{
            datastream::{
                DisplayConfig, DisplayState,
                effects::Effect,
                input::{InputAction, InputKey},
                limits::DisplayLimits,
            },
            protocol::gds::{RecordOptions, build_record, parse_record},
            terminal_type::ScreenSize,
        };

        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let indicators = Indicators {
            alarm_count: 0,
            message_waiting: false,
            error_message: false,
        };

        // Clear Unit + WTD -> cleared = true, restored = false
        let clear_wtd = build_record(
            2,
            &[0x04, 0x40, 0x04, 0x11, 0x00, 0x08, 0xc1],
            RecordOptions::default(),
        )
        .unwrap();
        let applied = state.apply_record(&clear_wtd).unwrap();
        assert!(applied.screen.cleared());
        assert!(!applied.screen.restored());

        // Local input clears stale `cleared` flag
        let input_applied = state.input(InputAction::Key(InputKey::Home)).unwrap();
        assert!(!input_applied.applied.screen.cleared());
        assert!(!input_applied.applied.screen.restored());

        // Save Screen (0x02) -> extract saved restore command bytes from SendRecord reply
        let save_rec = build_record(2, &[0x04, 0x02], RecordOptions::default()).unwrap();
        let saved = state.apply_record(&save_rec).unwrap();
        let reply = saved
            .effects
            .iter()
            .find_map(|e| match e {
                Effect::SendRecord(bytes) => Some(bytes.as_slice()),
                _ => None,
            })
            .expect("Save Screen should emit SendRecord");
        let parsed_reply = parse_record(reply).unwrap();
        // Save Screen reply data begins directly with ESC 0x12 <saved payload>
        let restore_body = parsed_reply.data;
        assert!(restore_body.starts_with(&[0x04, 0x12]));

        // Clear Unit again so cleared = true before Restore Screen
        let cleared_before = state.apply_record(&clear_wtd).unwrap();
        assert!(cleared_before.screen.cleared());

        // Restore Screen (0x12) -> restored = true, cleared = false
        let restore_rec = build_record(2, restore_body, RecordOptions::default()).unwrap();
        let restored = state.apply_record(&restore_rec).unwrap();
        assert!(restored.screen.restored());
        assert!(!restored.screen.cleared());
        let public = restored.screen.snapshot(&ScreenLimits::default()).unwrap();
        assert!(public.restored());
        assert!(!public.cleared());
        let update = DisplayUpdate {
            version: None,
            screen: restored.screen,
            status: restored.status,
            input_fields: state.input_fields().collect(),
            ccsid: 37,
            progress: restored.progress,
            aid: restored.aid,
        };
        let view = View::project(&update, "4".to_owned(), indicators).unwrap();
        assert!(view.restored);
        assert!(!view.cleared);
        assert_eq!(serde_json::to_value(&view).unwrap()["restored"], true);

        // Local input clears stale `restored` flag
        let after_input = state.input(InputAction::Key(InputKey::Home)).unwrap();
        assert!(!after_input.applied.screen.restored());
        assert!(!after_input.applied.screen.cleared());

        // Restore again, then WTD clears `restored`
        let restored2 = state.apply_record(&restore_rec).unwrap();
        assert!(restored2.screen.restored());
        let wtd_rec = build_record(
            2,
            &[0x04, 0x11, 0x00, 0x00, 0xc2],
            RecordOptions::default(),
        )
        .unwrap();
        let after_wtd = state.apply_record(&wtd_rec).unwrap();
        assert!(!after_wtd.screen.restored());
        let update = DisplayUpdate {
            version: None,
            screen: after_wtd.screen,
            status: after_wtd.status,
            input_fields: state.input_fields().collect(),
            ccsid: 37,
            progress: after_wtd.progress,
            aid: after_wtd.aid,
        };
        let view = View::project(&update, "5".to_owned(), indicators).unwrap();
        assert!(!view.restored);
        assert!(serde_json::to_value(&view).unwrap().get("restored").is_none());
    }
}
