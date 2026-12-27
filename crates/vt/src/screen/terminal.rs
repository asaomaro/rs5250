//! Map DEC and xterm controls onto the grid. The dispatcher returns protocol
//! replies to the caller; it neither owns a connection nor accesses the OS.

use std::fmt;

use zeroize::{Zeroize, Zeroizing};

use crate::{
    geometry::{MAX_COLUMNS, Size},
    parser::{Event, Parameter, Sequence},
};

use super::{
    Buffer, Cursor, Erase, InvalidHistory, Modes, MouseEncoding, MouseMode, Style, buffer::Glyph,
    charset::Charset, sgr,
};

const MAX_CELL_WORK: usize = 1_048_576;
// DEC service class 2 with ANSI colour. The owner controls the actual
// dimensions, so host-directed 80/132 switching is absent from DA (F4).
const DA1: &[u8] = b"\x1b[?62;22c";
const DA2: &[u8] = b"\x1b[>1;0;0c";

pub struct Budget {
    remaining: usize,
    effect_available: bool,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            remaining: MAX_CELL_WORK,
            effect_available: true,
        }
    }
}

impl Budget {
    pub(crate) fn set_effect_available(&mut self, available: bool) {
        self.effect_available = available;
    }

    fn require_effect(&self) -> Result<(), ApplyError> {
        if self.effect_available {
            Ok(())
        } else {
            Err(ApplyError::EffectLimit)
        }
    }

    fn checked_effect(&self, effect: Effect) -> Result<Effect, ApplyError> {
        if effect != Effect::None {
            self.require_effect()?;
        }
        Ok(effect)
    }

    fn edit(&mut self, cells: usize) -> Result<(), ApplyError> {
        self.require_effect()?;
        self.charge(cells)?;
        Ok(())
    }

    fn charge(&mut self, cells: usize) -> Result<(), WorkLimit> {
        self.remaining = self
            .remaining
            .checked_sub(cells)
            .ok_or(WorkLimit { changed: false })?;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorkLimit {
    /// A preceding part of a print run already modified the display.
    pub changed: bool,
}

impl fmt::Display for WorkLimit {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str("VT display work limit reached")
    }
}

impl std::error::Error for WorkLimit {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApplyError {
    Work(WorkLimit),
    EffectLimit,
}

impl From<WorkLimit> for ApplyError {
    fn from(error: WorkLimit) -> Self {
        Self::Work(error)
    }
}

impl fmt::Display for ApplyError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Work(error) => error.fmt(output),
            Self::EffectLimit => output.write_str("VT display effect limit reached"),
        }
    }
}

impl std::error::Error for ApplyError {}

#[derive(Eq, PartialEq)]
pub enum Effect {
    None,
    Changed,
    Bell,
    TitleChanged,
    Reset,
    Reply(Vec<u8>),
}

impl fmt::Debug for Effect {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str(match self {
            Self::None => "None",
            Self::Changed => "Changed",
            Self::Bell => "Bell",
            Self::TitleChanged => "TitleChanged",
            Self::Reset => "Reset",
            Self::Reply(_) => "Reply(<redacted>)",
        })
    }
}

#[derive(Clone, Copy)]
struct Saved {
    cursor: Cursor,
    style: Style,
    charsets: [Charset; 2],
    gl: usize,
    origin: bool,
}

pub struct Terminal {
    buffer: Buffer,
    modes: Modes,
    style: Style,
    title: Zeroizing<String>,
    tabs: [bool; MAX_COLUMNS as usize],
    charsets: [Charset; 2],
    gl: usize,
    saved: [Option<Saved>; 2],
    alternate_entry: Option<Saved>,
}

impl Terminal {
    pub fn new(size: Size, history_rows: usize) -> Result<Self, InvalidHistory> {
        let mut terminal = Self {
            buffer: Buffer::new(size, history_rows)?,
            modes: Modes::default(),
            style: Style::default(),
            title: Zeroizing::default(),
            tabs: [false; MAX_COLUMNS as usize],
            charsets: [Charset::default(); 2],
            gl: 0,
            saved: [None; 2],
            alternate_entry: None,
        };
        terminal.reset_tabs();
        Ok(terminal)
    }

    pub const fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    pub const fn modes(&self) -> Modes {
        self.modes
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn resize(&mut self, size: Size) -> bool {
        if self.buffer.size() == size {
            return false;
        }
        self.buffer.resize(size, self.style);
        self.reset_tabs();
        true
    }

    /// Apply one event with the caller's current receive-block budget.
    pub fn apply(&mut self, event: Event, budget: &mut Budget) -> Result<Effect, ApplyError> {
        match event {
            Event::Print(text) => self.print(text.expose(), budget),
            Event::Execute(code) => self.execute(code, budget),
            Event::Escape(sequence) => self.escape(sequence, budget),
            Event::Csi(sequence) => self.csi(sequence, budget),
            Event::Osc {
                command: 0 | 2,
                content,
            } => {
                budget.require_effect()?;
                self.title.zeroize();
                self.title.extend(
                    content
                        .expose()
                        .chars()
                        .filter(|scalar| !scalar.is_control()),
                );
                Ok(Effect::TitleChanged)
            }
            Event::Osc { .. } | Event::Dcs { .. } => Ok(Effect::None),
        }
    }

    fn print(&mut self, text: &str, budget: &mut Budget) -> Result<Effect, ApplyError> {
        if text.is_empty() {
            return Ok(Effect::None);
        }
        budget.require_effect()?;
        for (index, scalar) in text.chars().enumerate() {
            let error = |_| WorkLimit {
                changed: index != 0,
            };
            if is_combining(scalar) {
                budget.charge(1).map_err(error)?;
                if self.buffer.combine(scalar, self.style) {
                    continue;
                }
            }
            let glyph = self.charsets[self.gl]
                .map(scalar)
                .map_or_else(|| Glyph::unicode(scalar), Glyph::replaced);
            let cost = self
                .buffer
                .print_cost(glyph, self.modes.auto_wrap, self.modes.insert);
            budget.charge(cost).map_err(error)?;
            self.buffer
                .write_text_cell(glyph, self.style, self.modes.auto_wrap, self.modes.insert);
        }
        Ok(Effect::Changed)
    }

    fn execute(&mut self, code: u8, budget: &mut Budget) -> Result<Effect, ApplyError> {
        match code {
            0x07 => return budget.checked_effect(Effect::Bell),
            0x08 => {
                budget.edit(1)?;
                self.buffer.move_by(0, -1);
            }
            0x09 => {
                budget.edit(1)?;
                self.tab(1, true, budget)?;
            }
            0x0a..=0x0c => {
                budget.edit(1)?;
                self.line_feed(self.modes.new_line, budget)?;
            }
            b'\r' => {
                budget.edit(1)?;
                self.buffer.move_to(i32::from(self.buffer.cursor().row), 0);
            }
            0x0e | 0x0f => {
                self.gl = usize::from(code == 0x0e);
                return Ok(Effect::None);
            }
            _ => return Ok(Effect::None),
        }
        Ok(Effect::Changed)
    }

    fn line_feed(&mut self, carriage_return: bool, budget: &mut Budget) -> Result<(), WorkLimit> {
        if self.buffer.cursor().row == self.buffer.margins().1 {
            budget.charge(self.buffer.scroll_cost(1))?;
        }
        self.buffer.line_feed(self.style);
        if carriage_return {
            self.buffer.move_to(i32::from(self.buffer.cursor().row), 0);
        }
        Ok(())
    }

    fn escape(&mut self, sequence: Sequence, budget: &mut Budget) -> Result<Effect, ApplyError> {
        let command = sequence.final_byte;
        match sequence.intermediates.as_slice() {
            [b'('] | [b')'] => {
                self.charsets[usize::from(sequence.intermediates[0] == b')')] =
                    Charset::designated(command);
                return Ok(Effect::None);
            }
            [b'#'] if command == b'8' => {
                budget.edit(self.buffer.size().cells())?;
                self.buffer.alignment_test(self.style);
                return Ok(Effect::Changed);
            }
            [] => {}
            _ => return Ok(Effect::None),
        }
        match command {
            b'7' => return Ok(self.save()),
            b'8' => {
                budget.edit(1)?;
                self.restore_saved();
            }
            b'D' | b'E' => {
                budget.edit(1)?;
                self.line_feed(command == b'E', budget)?;
            }
            b'M' => {
                budget.edit(1)?;
                if self.buffer.cursor().row == self.buffer.margins().0 {
                    budget.charge(self.buffer.scroll_cost(1))?;
                }
                self.buffer.reverse_index(self.style);
            }
            b'H' => {
                self.tabs[usize::from(self.buffer.cursor().column)] = true;
                return Ok(Effect::None);
            }
            b'=' | b'>' => {
                let enabled = command == b'=';
                if self.modes.application_keypad == enabled {
                    return Ok(Effect::None);
                }
                budget.require_effect()?;
                self.modes.application_keypad = enabled;
            }
            b'c' => {
                let size = self.buffer.size();
                let surfaces = 1 + usize::from(self.buffer.alternate());
                budget.edit(
                    surfaces * size.cells()
                        + self.buffer.history_len() * usize::from(size.columns()),
                )?;
                self.soft_reset();
                self.alternate_entry = None;
                self.title.zeroize();
                self.buffer.hard_reset(Style::default());
                self.reset_tabs();
                return Ok(Effect::Reset);
            }
            _ => return Ok(Effect::None),
        }
        Ok(Effect::Changed)
    }

    fn csi(&mut self, sequence: Sequence, budget: &mut Budget) -> Result<Effect, ApplyError> {
        if sequence.intermediates == b"!"
            && sequence.prefix.is_none()
            && sequence.final_byte == b'p'
        {
            budget.edit(1)?;
            self.soft_reset();
            return Ok(Effect::Changed);
        }
        if !sequence.intermediates.is_empty() {
            return Ok(Effect::None);
        }

        let params = sequence.parameters.as_slice();
        let raw = |index| params.get(index).and_then(value);
        let first = raw(0);
        let count = default_one(first);
        let command = sequence.final_byte;
        if let Some(prefix) = sequence.prefix {
            return match (prefix, command) {
                (b'?', b'h' | b'l') => self.dec_modes(params, command == b'h', budget),
                (b'?', b'n') => budget.checked_effect(self.status(first, true)),
                (b'>', b'c') if device_query(params) => {
                    budget.checked_effect(Effect::Reply(DA2.to_vec()))
                }
                _ => Ok(Effect::None),
            };
        }

        let cursor = self.buffer.cursor();
        match command {
            b'@' | b'P' | b'X' => {
                budget.edit(usize::from(self.buffer.size().columns()) + 2)?;
                match command {
                    b'@' => self.buffer.insert_chars(count, self.style),
                    b'P' => self.buffer.delete_chars(count, self.style),
                    _ => self.buffer.erase_chars(count, self.style),
                }
            }
            b'A' | b'B' | b'e' | b'C' | b'a' | b'D' | b'E' | b'F' | b'G' | b'`' | b'H' | b'f'
            | b'd' => {
                budget.edit(1)?;
                let distance = i32::from(count);
                match command {
                    b'A' => self.vertical(-distance, cursor.column),
                    b'B' | b'e' => self.vertical(distance, cursor.column),
                    b'C' | b'a' => self.buffer.move_by(0, distance),
                    b'D' => self.buffer.move_by(0, -distance),
                    b'E' => self.vertical(distance, 0),
                    b'F' => self.vertical(-distance, 0),
                    b'G' | b'`' => self.buffer.move_to(i32::from(cursor.row), distance - 1),
                    b'd' => self.position(count, cursor.column + 1),
                    _ => self.position(count, default_one(raw(1))),
                }
            }
            b'I' | b'Z' => {
                budget.edit(1)?;
                self.tab(count, command == b'I', budget)?;
            }
            b'J' if first == Some(3) => {
                budget
                    .edit(self.buffer.history_len() * usize::from(self.buffer.size().columns()))?;
                self.buffer.clear_history();
            }
            b'J' => {
                budget
                    .edit(self.buffer.size().cells() + usize::from(self.buffer.size().columns()))?;
                self.buffer.erase_display(erase_mode(first), self.style);
            }
            b'K' => {
                budget.edit(usize::from(self.buffer.size().columns()) + 2)?;
                self.buffer.erase_line(erase_mode(first), self.style);
            }
            b'L' | b'M' | b'S' | b'T' => {
                budget.edit(self.buffer.scroll_cost(count))?;
                match command {
                    b'L' => self.buffer.insert_lines(count, self.style),
                    b'M' => self.buffer.delete_lines(count, self.style),
                    b'S' => self.buffer.scroll_up(count, self.style),
                    _ => self.buffer.scroll_down(count, self.style),
                }
            }
            b'c' if device_query(params) => {
                return budget.checked_effect(Effect::Reply(DA1.to_vec()));
            }
            b'g' => {
                match first.unwrap_or_default() {
                    0 => self.tabs[usize::from(cursor.column)] = false,
                    3 => self.tabs.fill(false),
                    _ => {}
                }
                return Ok(Effect::None);
            }
            b'h' | b'l' => return self.ansi_modes(params, command == b'h', budget),
            b'm' => {
                self.style = sgr::apply(self.style, params);
                return Ok(Effect::None);
            }
            b'n' => return budget.checked_effect(self.status(first, false)),
            b'r' => return self.set_region(params, budget),
            b's' => return Ok(self.save()),
            b'u' => {
                budget.edit(1)?;
                self.restore_saved();
            }
            _ => return Ok(Effect::None),
        }
        Ok(Effect::Changed)
    }

    fn dec_modes(
        &mut self,
        params: &[Parameter],
        enabled: bool,
        budget: &mut Budget,
    ) -> Result<Effect, ApplyError> {
        let mut next = self.modes;
        let mut clears = 0;
        let mut receives_alternate = false;
        let mut moves_cursor = false;
        for mode in params.iter().filter_map(value) {
            clears += usize::from(mode == 3);
            receives_alternate |= matches!(mode, 47 | 1047 | 1049);
            moves_cursor |= mode == 6 || (mode == 1048 && !enabled);
            Self::set_dec_flag(&mut next, mode, enabled);
        }

        let toggles_alternate = receives_alternate && enabled != self.buffer.alternate();
        let display_action = clears > 0 || toggles_alternate || moves_cursor;
        let changed = display_action || next != self.modes;
        if changed {
            let size = self.buffer.size();
            budget.edit(
                clears * (size.cells() + usize::from(size.columns()))
                    + usize::from(toggles_alternate) * size.cells()
                    + usize::from(moves_cursor),
            )?;
        }

        // Restore and capture take effect at their position in a mode list.
        for mode in params.iter().filter_map(value) {
            Self::set_dec_flag(&mut self.modes, mode, enabled);
            match mode {
                3 => {
                    // The owner chooses the dimensions and reports them
                    // through NAWS, while DECCOLM clears this presentation.
                    self.buffer.reset_margins();
                    self.modes.origin = false;
                    self.buffer.erase_display(Erase::All, self.style);
                    self.buffer.move_to(0, 0);
                }
                6 => self.position(1, 1),
                7 if !enabled => self.buffer.clear_wrap_pending(),
                47 | 1047 | 1049 => self.change_surface(enabled, mode == 1049),
                1048 if enabled => {
                    self.save();
                }
                1048 => self.restore_saved(),
                _ => {}
            }
        }
        Ok(change_effect(changed))
    }

    fn set_dec_flag(modes: &mut Modes, mode: u16, enabled: bool) {
        match mode {
            1 => modes.application_cursor = enabled,
            3 => modes.columns_132 = enabled,
            5 => modes.reverse_video = enabled,
            6 => modes.origin = enabled,
            7 => modes.auto_wrap = enabled,
            25 => modes.cursor_visible = enabled,
            1000 => Self::set_mouse(modes, MouseMode::Click, enabled),
            1002 => Self::set_mouse(modes, MouseMode::Drag, enabled),
            1003 => Self::set_mouse(modes, MouseMode::Any, enabled),
            1006 => {
                modes.mouse_encoding = if enabled {
                    MouseEncoding::Sgr
                } else {
                    MouseEncoding::X10
                }
            }
            2004 => modes.bracketed_paste = enabled,
            _ => {}
        }
    }

    fn ansi_modes(
        &mut self,
        params: &[Parameter],
        enabled: bool,
        budget: &Budget,
    ) -> Result<Effect, ApplyError> {
        let mut next = self.modes;
        for mode in params.iter().filter_map(value) {
            match mode {
                4 => next.insert = enabled,
                20 => next.new_line = enabled,
                _ => {}
            }
        }
        let effect = budget.checked_effect(change_effect(next != self.modes))?;
        self.modes = next;
        Ok(effect)
    }

    fn set_mouse(modes: &mut Modes, mode: MouseMode, enabled: bool) {
        if enabled {
            modes.mouse = mode;
        } else if modes.mouse == mode {
            modes.mouse = MouseMode::Off;
        }
    }

    fn set_region(
        &mut self,
        params: &[Parameter],
        budget: &mut Budget,
    ) -> Result<Effect, ApplyError> {
        if params.len() > 2
            || params
                .iter()
                .any(|parameter| matches!(parameter, Parameter::Group(_)))
        {
            return Ok(Effect::None);
        }
        let top = default_one(params.first().and_then(value)) - 1;
        let rows = self.buffer.size().rows();
        // DEC and xterm validate the usable region; clamp an oversized bottom
        // to the visible screen before rejecting an equal or reversed range.
        let bottom = params
            .get(1)
            .and_then(value)
            .filter(|&part| part != 0)
            .unwrap_or(rows)
            .min(rows)
            - 1;
        if !self.buffer.valid_margins(top, bottom) {
            return Ok(Effect::None);
        }
        budget.edit(1)?;
        self.buffer.set_margins(top, bottom);
        self.position(1, 1);
        Ok(Effect::Changed)
    }

    fn position(&mut self, row: u16, column: u16) {
        let (top, bottom) = if self.modes.origin {
            self.buffer.margins()
        } else {
            (0, self.buffer.size().rows() - 1)
        };
        let target = i32::from(top) + i32::from(row) - 1;
        self.buffer.move_to(
            target.clamp(i32::from(top), i32::from(bottom)),
            i32::from(column) - 1,
        );
    }

    fn vertical(&mut self, amount: i32, column: u16) {
        let cursor = self.buffer.cursor().row;
        let (top, bottom) = self.buffer.margins();
        // The relative movement encounters a scroll margin in its direction
        // even with DECOM off. A cursor outside that margin stays outside
        // when moving away from it (VT220 §4.7).
        let min_row = if self.modes.origin || cursor >= top {
            top
        } else {
            0
        };
        let max_row = if self.modes.origin || cursor <= bottom {
            bottom
        } else {
            self.buffer.size().rows() - 1
        };
        let row = (i32::from(cursor) + amount).clamp(i32::from(min_row), i32::from(max_row));
        self.buffer.move_to(row, i32::from(column));
    }

    fn status(&self, request: Option<u16>, private: bool) -> Effect {
        match request {
            Some(5) => Effect::Reply(b"\x1b[0n".to_vec()),
            Some(6) => {
                let cursor = self.buffer.cursor();
                let top = if self.modes.origin {
                    self.buffer.margins().0
                } else {
                    0
                };
                let row = cursor.row.saturating_sub(top) + 1;
                let prefix = if private { "?" } else { "" };
                Effect::Reply(format!("\x1b[{prefix}{row};{}R", cursor.column + 1).into_bytes())
            }
            _ => Effect::None,
        }
    }

    fn reset_tabs(&mut self) {
        self.tabs.fill(false);
        for column in (8..self.buffer.size().columns()).step_by(8) {
            self.tabs[usize::from(column)] = true;
        }
    }

    fn tab(&mut self, count: u16, forward: bool, budget: &mut Budget) -> Result<(), WorkLimit> {
        let cursor = self.buffer.cursor();
        let column = usize::from(cursor.column);
        let last = usize::from(self.buffer.size().columns() - 1);
        budget.charge(if forward { last - column } else { column })?;
        let index = usize::from(count - 1);
        let target = if forward {
            (column + 1..=last)
                .filter(|&position| self.tabs[position])
                .nth(index)
                .unwrap_or(last)
        } else {
            (0..column)
                .rev()
                .filter(|&position| self.tabs[position])
                .nth(index)
                .unwrap_or_default()
        };
        self.buffer.move_by(0, target as i32 - column as i32);
        Ok(())
    }

    fn capture(&self) -> Saved {
        Saved {
            cursor: self.buffer.cursor(),
            style: self.style,
            charsets: self.charsets,
            gl: self.gl,
            origin: self.modes.origin,
        }
    }

    fn save(&mut self) -> Effect {
        self.saved[usize::from(self.buffer.alternate())] = Some(self.capture());
        Effect::None
    }

    fn restore_saved(&mut self) {
        let saved = self.saved[usize::from(self.buffer.alternate())];
        self.restore(saved);
    }

    fn restore(&mut self, saved: Option<Saved>) {
        if let Some(saved) = saved {
            self.restore_attributes(saved);
            self.buffer
                .move_to(i32::from(saved.cursor.row), i32::from(saved.cursor.column));
        } else {
            self.position(1, 1);
        }
    }

    fn restore_attributes(&mut self, saved: Saved) {
        self.style = saved.style;
        self.charsets = saved.charsets;
        self.gl = saved.gl;
        self.modes.origin = saved.origin;
    }

    fn change_surface(&mut self, enabled: bool, save_primary: bool) {
        if enabled && !self.buffer.alternate() {
            self.alternate_entry = save_primary.then(|| self.capture());
            self.saved[1] = None;
            self.buffer.enter_alternate(self.style);
        } else if !enabled && self.buffer.alternate() {
            let alt_cursor = self.buffer.cursor();
            self.buffer.leave_alternate();
            if let Some(saved) = self.alternate_entry.take() {
                // The primary surface adjusts its cursor when a hidden resize
                // displaces rows. A saved pre-resize coordinate would undo it.
                self.restore_attributes(saved);
            } else if !save_primary {
                self.buffer
                    .move_to(i32::from(alt_cursor.row), i32::from(alt_cursor.column));
            }
            self.saved[1] = None;
        }
    }

    fn soft_reset(&mut self) {
        self.modes = Modes::default();
        self.style = Style::default();
        self.charsets = [Charset::default(); 2];
        self.gl = 0;
        self.saved = [None; 2];
        self.buffer.reset_margins();
        self.buffer.clear_wrap_pending();
    }
}

fn change_effect(changed: bool) -> Effect {
    if changed {
        Effect::Changed
    } else {
        Effect::None
    }
}

fn value(parameter: &Parameter) -> Option<u16> {
    match *parameter {
        Parameter::Value(number) => number,
        Parameter::Group(_) => None,
    }
}

fn device_query(params: &[Parameter]) -> bool {
    matches!(params, [] | [Parameter::Value(None | Some(0))])
}

fn default_one(value: Option<u16>) -> u16 {
    value.unwrap_or_default().max(1)
}

fn erase_mode(value: Option<u16>) -> Erase {
    match value {
        Some(1) => Erase::BeforeCursor,
        Some(2) => Erase::All,
        _ => Erase::AfterCursor,
    }
}

fn is_combining(scalar: char) -> bool {
    matches!(scalar as u32, 0x0300..=0x036f | 0x1ab0..=0x1aff | 0x20d0..=0x20ff | 0x3099..=0x309a | 0xfe00..=0xfe0f | 0xfe20..=0xfe2f)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod round2_tests {
    use super::*;
    use crate::{codec::Encoding, parser::Parser, screen::Width};

    fn run(term: &mut Terminal, bytes: &[u8]) {
        let mut parser = Parser::new(Encoding::Utf8).unwrap();
        let mut budget = Budget::default();
        let mut handle = |event| {
            term.apply(event, &mut budget).unwrap();
        };
        for &byte in bytes {
            parser.push(byte, &mut handle).unwrap();
        }
        parser.flush_text(&mut handle).unwrap();
    }

    #[test]
    fn backspace_on_wrap_pending_moves_left_and_avoids_continuation() {
        let mut term = Terminal::new(Size::new(2, 4).unwrap(), 0).unwrap();
        run(&mut term, b"abcd");
        assert!(term.buffer().wrap_pending());
        assert_eq!(term.buffer().cursor(), Cursor { row: 0, column: 3 });
        run(&mut term, b"\x08");
        assert!(!term.buffer().wrap_pending());
        assert_eq!(term.buffer().cursor(), Cursor { row: 0, column: 2 });

        // Wide character ending at right margin: cursor must land on Wide cell, not Continuation
        let mut wide = Terminal::new(Size::new(2, 4).unwrap(), 0).unwrap();
        run(&mut wide, "ab漢".as_bytes());
        assert!(wide.buffer().wrap_pending());
        run(&mut wide, b"\x08");
        assert!(!wide.buffer().wrap_pending());
        let cursor = wide.buffer().cursor();
        assert_eq!(cursor, Cursor { row: 0, column: 2 });
        assert_ne!(
            wide.buffer().cell(cursor.row, cursor.column).unwrap().width,
            Width::Continuation
        );
    }

    #[test]
    fn ech_ich_dch_clear_wrap_pending() {
        for seq in [b"\x1b[1X".as_slice(), b"\x1b[1@".as_slice(), b"\x1b[1P".as_slice()] {
            let mut term = Terminal::new(Size::new(2, 4).unwrap(), 0).unwrap();
            run(&mut term, b"abcd");
            assert!(term.buffer().wrap_pending());
            run(&mut term, seq);
            assert!(!term.buffer().wrap_pending());
        }
    }

    #[test]
    fn alternate_resets_margins_and_1047_copies_cursor_back() {
        let mut term = Terminal::new(Size::new(5, 8).unwrap(), 0).unwrap();
        run(&mut term, b"\x1b[2;4r");
        assert_eq!(term.buffer().margins(), (1, 3));
        run(&mut term, b"\x1b[?1047h");
        assert_eq!(term.buffer().margins(), (0, 4));
        run(&mut term, b"\x1b[4;6H\x1b[?1047l");
        assert_eq!(term.buffer().cursor(), Cursor { row: 3, column: 5 });
        assert_eq!(term.buffer().margins(), (1, 3));
    }

    #[test]
    fn deccolm_resets_margins_and_origin_mode() {
        let mut term = Terminal::new(Size::new(5, 8).unwrap(), 0).unwrap();
        run(&mut term, b"\x1b[2;4r\x1b[?6h");
        assert_eq!(term.buffer().margins(), (1, 3));
        assert!(term.modes().origin);
        run(&mut term, b"\x1b[?3h");
        assert_eq!(term.buffer().margins(), (0, 4));
        assert!(!term.modes().origin);
        assert_eq!(term.buffer().cursor(), Cursor { row: 0, column: 0 });
    }
}
