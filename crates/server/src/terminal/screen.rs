//! Media sent over HTTP is derived only from the already masked native screen.

use serde::Serialize;
use ts5250_tn5250::{
    datastream::input::FieldInputInfo,
    screen::{
        error::ScreenError,
        field::{ContinuedSegment, DbcsType, FieldSpec, Progression, SelfCheck, Shift},
        grid::GridDirection,
        limits::ScreenLimits,
        model::{PublicCell, PublicContent, Screen},
        scrollbar::{ScreenScrollbar, ScrollbarAxis, ScrollbarPaint},
        selection::SelectionKind,
        window::WindowLabel,
    },
    session::conversation::{DisplayUpdate, Indicators},
};

#[derive(Serialize)]
pub(super) struct View {
    version: String,
    ccsid: u32,
    rows: usize,
    cols: usize,
    cells: Vec<Cell>,
    cell_kinds: Vec<&'static str>,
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
    continued: Option<&'static str>,
    progression: Option<usize>,
    sequential_progression: bool,
    unicode_ccsid: Option<u16>,
    maximum_return_bytes: Option<u16>,
    self_check: Option<&'static str>,
}

impl FieldMetadata {
    fn new(field: &FieldSpec, input: &FieldInputInfo) -> Self {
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
        let a = cell.attribute;
        let style = u8::from(a.reverse())
            | (u8::from(a.underline()) << 1)
            | (u8::from(a.blink()) << 2)
            | (u8::from(a.column_separator()) << 3);
        Self(cell.content.semantic(), width, a.color() as u8, style)
    }
}

#[derive(Serialize)]
struct Edge(usize, &'static str, Option<(u8, u8)>);

#[derive(Serialize)]
struct Window {
    origin: usize,
    width: u8,
    depth: u8,
    active: bool,
    title: Option<(usize, u16)>,
    footer: Option<(usize, u16)>,
}

#[derive(Serialize)]
struct Selection {
    kind: &'static str,
    choices: Vec<Choice>,
    bar: Option<Bar>,
}

#[derive(Serialize)]
struct Choice {
    origin: usize,
    text_start: usize,
    text_length: u16,
    available: bool,
    selected: bool,
    focused: bool,
}

#[derive(Serialize)]
struct Bar {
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
            .map(|(field, input)| FieldMetadata::new(field, input))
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
            .map(|(i, w)| Window {
                origin: w.origin,
                width: w.width,
                depth: w.depth,
                active: screen.active_window() == Some(i),
                title: w.title.map(label),
                footer: w.footer.map(label),
            })
            .collect();
        let focus = screen.selection_focus();
        let selections = screen
            .selections()
            .iter()
            .enumerate()
            .map(|(field, s)| Selection {
                kind: match s.kind {
                    SelectionKind::SingleChoice => "single",
                    SelectionKind::MultipleChoice => "multiple",
                    SelectionKind::MenuBar => "menu",
                    SelectionKind::PushButtons => "button",
                },
                choices: s
                    .choices
                    .iter()
                    .enumerate()
                    .map(|(choice, c)| Choice {
                        origin: c.origin,
                        text_start: c.text_start,
                        text_length: c.text_length,
                        available: c.available,
                        selected: c.selected,
                        focused: focus.is_some_and(|f| f.field == field && f.choice == choice),
                    })
                    .collect(),
                bar: s.scrollbar.map(|b| Bar::project(&display.screen, b.into())),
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
        Ok(Self {
            version,
            ccsid: display.ccsid,
            rows: geometry.rows(),
            cols: geometry.cols(),
            cells,
            cell_kinds,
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
        let value = serde_json::to_value(FieldMetadata::new(&field(), &input())).unwrap();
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
        let none = serde_json::to_value(FieldMetadata::new(&f, &input())).unwrap();
        f.progress = Progression::Sequential;
        let sequential = serde_json::to_value(FieldMetadata::new(&f, &input())).unwrap();
        assert_eq!(none["progression"], serde_json::Value::Null);
        assert_eq!(sequential["progression"], serde_json::Value::Null);
        assert_eq!(none["sequential_progression"], false);
        assert_eq!(sequential["sequential_progression"], true);
    }
}
