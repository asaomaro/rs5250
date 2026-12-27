//! Physical slots own wide glyphs. Editing a range breaks a pair at its
//! boundaries before rotating or resizing slots, so halves cannot be joined
//! to an unrelated glyph. DEC control meaning is applied by the caller.

use std::{collections::VecDeque, fmt, ops::Range};

use ts5250_base::width::is_full_width;

use crate::geometry::Size;

use super::{
    CellView, Cursor, Style, Width,
    types::{Cell, MAX_MARKS},
};

pub const DEFAULT_HISTORY_ROWS: usize = 1000;
pub const MAX_HISTORY_ROWS: usize = 4096;
pub const MAX_HISTORY_CELLS: usize = 262_144;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidHistory;

impl fmt::Display for InvalidHistory {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str("VT history exceeds its row limit")
    }
}

impl std::error::Error for InvalidHistory {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Erase {
    AfterCursor,
    BeforeCursor,
    All,
}

type Line = Box<[Cell]>;

struct Surface {
    size: Size,
    lines: Vec<Line>,
    cursor: Cursor,
    wrap_pending: bool,
    top: u16,
    bottom: u16,
}

impl Surface {
    fn new(size: Size, style: Style) -> Self {
        Self {
            size,
            lines: (0..size.rows())
                .map(|_| blank_line(size.columns(), style))
                .collect(),
            cursor: Cursor::default(),
            wrap_pending: false,
            top: 0,
            bottom: size.rows() - 1,
        }
    }

    fn move_to(&mut self, row: i32, column: i32, forward: bool) {
        let row = row.clamp(0, i32::from(self.size.rows()) - 1) as u16;
        let mut column = column.clamp(0, i32::from(self.size.columns()) - 1) as u16;
        if self.lines[usize::from(row)][usize::from(column)].width == Width::Continuation {
            // A relative move to the right must progress past a wide
            // glyph even when its first destination is the continuation.
            if forward && column + 1 < self.size.columns() {
                column += 1;
            } else {
                column -= 1;
            }
        }
        self.cursor = Cursor { row, column };
        self.wrap_pending = false;
    }

    fn line(&mut self) -> &mut [Cell] {
        &mut self.lines[usize::from(self.cursor.row)]
    }

    fn remaining_lines(&mut self) -> Option<&mut [Line]> {
        if self.cursor.row < self.top || self.cursor.row > self.bottom {
            return None;
        }
        Some(&mut self.lines[usize::from(self.cursor.row)..=usize::from(self.bottom)])
    }

    fn resize(&mut self, size: Size, style: Style) -> Vec<Line> {
        // Keep the cursor's line. First discard rows below it, then move
        // the necessary top rows out of the viewport (research F4).
        let keep = self.size.rows().min(size.rows().max(self.cursor.row + 1));
        self.lines.truncate(usize::from(keep));
        let above = keep.saturating_sub(size.rows());
        let displaced = self.lines.drain(..usize::from(above)).collect();
        self.lines.resize_with(usize::from(size.rows()), || {
            blank_line(size.columns(), style)
        });
        if size.columns() != self.size.columns() {
            for line in &mut self.lines {
                resize_line(line, size.columns(), style);
            }
        }
        self.size = size;
        self.top = 0;
        self.bottom = size.rows() - 1;
        self.move_to(
            i32::from(self.cursor.row - above),
            i32::from(self.cursor.column),
            false,
        );
        displaced
    }
}

pub struct Buffer {
    primary: Surface,
    alternate: Option<Surface>,
    history: VecDeque<Line>,
    history_limit: usize,
    history_total: u64,
}

impl Buffer {
    pub fn new(size: Size, history_limit: usize) -> Result<Self, InvalidHistory> {
        if history_limit > MAX_HISTORY_ROWS {
            return Err(InvalidHistory);
        }
        Ok(Self {
            primary: Surface::new(size, Style::default()),
            alternate: None,
            history: VecDeque::new(),
            history_limit,
            history_total: 0,
        })
    }

    pub const fn size(&self) -> Size {
        self.primary.size
    }

    pub const fn alternate(&self) -> bool {
        self.alternate.is_some()
    }

    pub fn cursor(&self) -> Cursor {
        self.active().cursor
    }

    pub fn margins(&self) -> (u16, u16) {
        let screen = self.active();
        (screen.top, screen.bottom)
    }

    pub fn wrap_pending(&self) -> bool {
        self.active().wrap_pending
    }

    pub fn clear_wrap_pending(&mut self) {
        self.active_mut().wrap_pending = false;
    }

    pub fn row(&self, row: u16) -> Option<impl ExactSizeIterator<Item = CellView<'_>>> {
        self.active()
            .lines
            .get(usize::from(row))
            .map(|line| line.iter().map(Cell::view))
    }

    pub fn cell(&self, row: u16, column: u16) -> Option<CellView<'_>> {
        self.active()
            .lines
            .get(usize::from(row))?
            .get(usize::from(column))
            .map(Cell::view)
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    pub const fn history_total(&self) -> u64 {
        self.history_total
    }

    pub fn history_row(&self, index: usize) -> Option<impl ExactSizeIterator<Item = CellView<'_>>> {
        self.history
            .get(index)
            .map(|line| line.iter().map(Cell::view))
    }

    pub fn move_to(&mut self, row: i32, column: i32) {
        self.active_mut().move_to(row, column, false);
    }

    pub fn move_by(&mut self, rows: i32, columns: i32) {
        let cursor = self.cursor();
        self.active_mut().move_to(
            i32::from(cursor.row).saturating_add(rows),
            i32::from(cursor.column).saturating_add(columns),
            columns > 0,
        );
    }

    pub(super) fn valid_margins(&self, top: u16, bottom: u16) -> bool {
        top < bottom && bottom < self.size().rows()
    }

    pub fn set_margins(&mut self, top: u16, bottom: u16) -> bool {
        if !self.valid_margins(top, bottom) {
            return false;
        }
        let screen = self.active_mut();
        screen.top = top;
        screen.bottom = bottom;
        true
    }

    pub fn reset_margins(&mut self) {
        let screen = self.active_mut();
        screen.top = 0;
        screen.bottom = screen.size.rows() - 1;
    }

    /// Leave the cursor at the right margin until a subsequent printable
    /// scalar wraps. A width-two glyph cannot occupy a one-column screen.
    pub fn write(&mut self, scalar: char, style: Style, auto_wrap: bool) {
        self.write_text_cell(Glyph::unicode(scalar), style, auto_wrap, false);
    }

    pub(super) fn write_text_cell(
        &mut self,
        glyph: Glyph,
        style: Style,
        auto_wrap: bool,
        insert: bool,
    ) {
        let columns = self.size().columns();
        let Glyph { scalar, width } = glyph;
        if width > columns {
            return;
        }

        let blank = style.erased();
        if self.wrap_pending() && auto_wrap {
            self.active_mut().cursor.column = 0;
            self.line_feed(blank);
        }
        if width == 2 && self.cursor().column == columns - 1 {
            if !auto_wrap {
                return;
            }
            let screen = self.active_mut();
            let last = usize::from(screen.cursor.column);
            erase_range(screen.line(), last..last + 1, blank);
            screen.cursor.column = 0;
            self.line_feed(blank);
        }

        // In insertion mode the shifted cells belong to the destination row,
        // after both deferred and width-two margin wrapping have completed.
        if insert {
            self.insert_chars(width, style);
        }
        let screen = self.active_mut();
        let start = usize::from(screen.cursor.column);
        let end = start + usize::from(width);
        let line = screen.line();
        split_pair(line, start, blank);
        split_pair(line, end, blank);
        if width == 2 {
            line[start] = Cell::new(Some(scalar), Width::Wide, style);
            line[start + 1] = Cell::new(None, Width::Continuation, style);
        } else {
            line[start] = Cell::new(Some(scalar), Width::Single, style);
        }
        screen.cursor.column = (end as u16).min(columns - 1);
        screen.wrap_pending = end == usize::from(columns) && auto_wrap;
    }

    /// Count row rotations and replaced cells before editing the display.
    pub(super) fn scroll_cost(&self, count: u16) -> usize {
        let (top, bottom) = self.margins();
        let rows = bottom - top + 1;
        usize::from(rows) + 2 * usize::from(count.min(rows)) * usize::from(self.size().columns())
    }

    pub(super) fn print_cost(&self, glyph: Glyph, auto_wrap: bool, insert: bool) -> usize {
        let columns = self.size().columns();
        let wide_at_margin = glyph.width == 2 && columns > 1 && self.cursor().column == columns - 1;
        let scroll = auto_wrap
            && (self.wrap_pending() || wide_at_margin)
            && self.cursor().row == self.margins().1;
        4 + if insert { usize::from(columns) } else { 0 }
            + if scroll { self.scroll_cost(1) } else { 0 }
    }

    /// Attach to the previous glyph, even if its right slot is the margin.
    /// Additional marks past the per-cell limit consume no extra slot.
    pub fn combine(&mut self, scalar: char, style: Style) -> bool {
        let screen = self.active_mut();
        let column = screen.cursor.column;
        let previous = if screen.wrap_pending {
            Some(column)
        } else {
            column.checked_sub(1)
        };
        let Some(previous) = previous else {
            return false;
        };
        let line = screen.line();
        let index = usize::from(previous);
        let index = index - usize::from(line[index].width == Width::Continuation);
        let cell = &mut line[index];
        if cell.scalar.is_none() {
            return false;
        }
        // A concealed mark cannot inherit the visibility of its base cell.
        // Consume it without changing the visible glyph or cursor.
        if !style.hidden && cell.combining.as_deref().unwrap_or_default().len() < MAX_MARKS {
            let mut marks = cell.combining.take().map_or_else(Vec::new, Vec::from);
            marks.push(scalar);
            cell.combining = Some(marks.into_boxed_slice());
        }
        true
    }

    pub fn line_feed(&mut self, style: Style) {
        let screen = self.active_mut();
        screen.wrap_pending = false;
        if screen.cursor.row == screen.bottom {
            self.scroll_up(1, style);
        } else if screen.cursor.row < screen.size.rows() - 1 {
            screen.cursor.row += 1;
        }
    }

    pub fn reverse_index(&mut self, style: Style) {
        let screen = self.active_mut();
        screen.wrap_pending = false;
        if screen.cursor.row == screen.top {
            self.scroll_down(1, style);
        } else if screen.cursor.row > 0 {
            screen.cursor.row -= 1;
        }
    }

    pub fn scroll_up(&mut self, count: u16, style: Style) {
        let (top, bottom) = self.margins();
        let rows = self.size().rows();
        let columns = self.size().columns();
        let primary_scroll = !self.alternate() && top == 0 && bottom == rows - 1;
        let count = usize::from(count.min(bottom - top + 1));
        if primary_scroll {
            self.history_total = self.history_total.saturating_add(count as u64);
        }
        let remember = primary_scroll && self.history_limit > 0;
        let lines = &mut self.active_mut().lines[usize::from(top)..=usize::from(bottom)];
        lines.rotate_left(count);
        let bottom = lines.len() - count;
        let vacated = &mut lines[bottom..];
        if remember {
            let displaced: Vec<_> = vacated
                .iter_mut()
                .map(|line| std::mem::replace(line, blank_line(columns, style)))
                .collect();
            for line in displaced {
                self.remember(line);
            }
        } else {
            blank_lines(vacated, style);
        }
    }

    pub fn scroll_down(&mut self, count: u16, style: Style) {
        let screen = self.active_mut();
        let lines = &mut screen.lines[usize::from(screen.top)..=usize::from(screen.bottom)];
        let count = usize::from(count).min(lines.len());
        lines.rotate_right(count);
        blank_lines(&mut lines[..count], style);
    }

    pub fn erase_line(&mut self, mode: Erase, style: Style) {
        let screen = self.active_mut();
        let column = usize::from(screen.cursor.column);
        let width = usize::from(screen.size.columns());
        let range = match mode {
            Erase::AfterCursor => column..width,
            Erase::BeforeCursor => 0..column + 1,
            Erase::All => 0..width,
        };
        erase_range(screen.line(), range, style);
        screen.wrap_pending = false;
    }

    pub fn erase_display(&mut self, mode: Erase, style: Style) {
        self.erase_line(mode, style);
        let screen = self.active_mut();
        let row = usize::from(screen.cursor.row);
        match mode {
            Erase::AfterCursor => blank_lines(&mut screen.lines[row + 1..], style),
            Erase::BeforeCursor => blank_lines(&mut screen.lines[..row], style),
            Erase::All => blank_lines(&mut screen.lines, style),
        }
    }

    pub fn erase_chars(&mut self, count: u16, style: Style) {
        let screen = self.active_mut();
        screen.wrap_pending = false;
        let start = usize::from(screen.cursor.column);
        let end = (start + usize::from(count)).min(usize::from(screen.size.columns()));
        if start < end {
            erase_range(screen.line(), start..end, style);
        }
    }

    pub fn insert_chars(&mut self, count: u16, style: Style) {
        let screen = self.active_mut();
        screen.wrap_pending = false;
        let start = usize::from(screen.cursor.column);
        let line = screen.line();
        let count = usize::from(count).min(line.len() - start);
        if count == 0 {
            return;
        }
        split_pair(line, start, style);
        split_pair(line, line.len() - count, style);
        line[start..].rotate_right(count);
        line[start..start + count].fill(Cell::blank(style));
    }

    pub fn delete_chars(&mut self, count: u16, style: Style) {
        let screen = self.active_mut();
        screen.wrap_pending = false;
        let start = usize::from(screen.cursor.column);
        let line = screen.line();
        let count = usize::from(count).min(line.len() - start);
        if count == 0 {
            return;
        }
        split_pair(line, start, style);
        split_pair(line, start + count, style);
        line[start..].rotate_left(count);
        let bottom = line.len() - count;
        line[bottom..].fill(Cell::blank(style));
    }

    pub fn insert_lines(&mut self, count: u16, style: Style) {
        let screen = self.active_mut();
        if let Some(lines) = screen.remaining_lines() {
            let count = usize::from(count).min(lines.len());
            lines.rotate_right(count);
            blank_lines(&mut lines[..count], style);
            screen.cursor.column = 0;
            screen.wrap_pending = false;
        }
    }

    pub fn delete_lines(&mut self, count: u16, style: Style) {
        let screen = self.active_mut();
        if let Some(lines) = screen.remaining_lines() {
            let count = usize::from(count).min(lines.len());
            lines.rotate_left(count);
            let bottom = lines.len() - count;
            blank_lines(&mut lines[bottom..], style);
            screen.cursor.column = 0;
            screen.wrap_pending = false;
        }
    }

    pub fn enter_alternate(&mut self, style: Style) {
        if self.alternate.is_none() {
            let mut alternate = Surface::new(self.size(), style);
            alternate.cursor = self.primary.cursor;
            self.alternate = Some(alternate);
        }
    }

    pub fn leave_alternate(&mut self) {
        if self.alternate.take().is_some() {
            self.primary.wrap_pending = false;
        }
    }

    pub fn resize(&mut self, size: Size, style: Style) {
        if size == self.size() {
            return;
        }
        let history_capacity = self.history_capacity(size.columns());
        while self.history.len() > history_capacity {
            self.history.pop_front();
        }
        if self.size().columns() != size.columns() {
            for line in &mut self.history {
                resize_line(line, size.columns(), style);
            }
        }
        let rows = self.primary.resize(size, style);
        if let Some(alternate) = &mut self.alternate {
            alternate.resize(size, style);
        } else {
            self.history_total = self.history_total.saturating_add(rows.len() as u64);
            if self.history_limit > 0 {
                for mut line in rows {
                    resize_line(&mut line, size.columns(), style);
                    self.remember(line);
                }
            }
        }
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn hard_reset(&mut self, style: Style) {
        self.alternate = None;
        self.clear_history();
        self.history_total = 0;
        self.primary = Surface::new(self.size(), style);
    }

    pub(super) fn alignment_test(&mut self, style: Style) {
        let screen = self.active_mut();
        for line in &mut screen.lines {
            line.fill(Cell::new(Some('E'), Width::Single, style));
        }
        screen.move_to(0, 0, false);
    }

    fn active(&self) -> &Surface {
        self.alternate.as_ref().unwrap_or(&self.primary)
    }

    fn active_mut(&mut self) -> &mut Surface {
        self.alternate.as_mut().unwrap_or(&mut self.primary)
    }

    fn history_capacity(&self, columns: u16) -> usize {
        self.history_limit
            .min(MAX_HISTORY_CELLS / usize::from(columns))
    }

    fn remember(&mut self, line: Line) {
        let capacity = self.history_capacity(self.size().columns());
        if capacity > 0 {
            if self.history.len() == capacity {
                self.history.pop_front();
            }
            self.history.push_back(line);
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Glyph {
    scalar: char,
    width: u16,
}

impl Glyph {
    pub(super) fn unicode(scalar: char) -> Self {
        let mut utf8 = [0; 4];
        Self {
            scalar,
            width: 1 + u16::from(is_full_width(scalar.encode_utf8(&mut utf8))),
        }
    }

    /// VT220 GL replacements use the original ASCII cell width even when the
    /// Unicode scalar used for presentation is ambiguous in a Japanese grid.
    pub(super) const fn replaced(scalar: char) -> Self {
        Self { scalar, width: 1 }
    }
}

fn blank_line(columns: u16, style: Style) -> Line {
    vec![Cell::blank(style); usize::from(columns)].into_boxed_slice()
}

fn blank_lines(lines: &mut [Line], style: Style) {
    for row in lines {
        row.fill(Cell::blank(style));
    }
}

fn split_pair(line: &mut [Cell], boundary: usize, style: Style) {
    if boundary < line.len() && line[boundary].width == Width::Continuation {
        line[boundary - 1..=boundary].fill(Cell::blank(style));
    }
}

fn erase_range(line: &mut [Cell], cells: Range<usize>, style: Style) {
    split_pair(line, cells.start, style);
    split_pair(line, cells.end, style);
    line[cells].fill(Cell::blank(style));
}

fn resize_line(line: &mut Line, columns: u16, style: Style) {
    let width = usize::from(columns);
    if line.len() == width {
        return;
    }
    let mut resized = std::mem::take(line).into_vec();
    split_pair(&mut resized, width, style);
    resized.resize(width, Cell::blank(style));
    *line = resized.into_boxed_slice();
}
