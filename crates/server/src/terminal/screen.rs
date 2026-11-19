//! Media sent over HTTP is derived only from the already masked native screen.

use serde::Serialize;
use ts5250_tn5250::{
    screen::{
        error::ScreenError,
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
    rows: usize,
    cols: usize,
    cells: Vec<Cell>,
    grid: Vec<Edge>,
    windows: Vec<Window>,
    selections: Vec<Selection>,
    scrollbars: Vec<Bar>,
    scrollbar_glyphs: Vec<(usize, &'static str, &'static str)>,
    cursor: Option<usize>,
    caret_position: usize,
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
            rows: geometry.rows(),
            cols: geometry.cols(),
            cells,
            grid,
            windows,
            selections,
            scrollbars,
            scrollbar_glyphs,
            cursor: status.cursor_visible.then_some(status.cursor),
            caret_position: status.cursor,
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
