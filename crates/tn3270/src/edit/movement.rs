use ts5250_ebcdic::SI;

use crate::screen::{CellKind, Data, Screen};

use super::{EditKey, EditReason, Editor, Region, clear_data, data, position, require_unlocked};

impl Editor {
    pub(crate) fn apply_key(
        &mut self,
        screen: &mut Screen,
        key: EditKey,
    ) -> Result<bool, EditReason> {
        require_unlocked(screen)?;
        let cursor = screen.cursor();
        let region = Region::at(screen, cursor);
        match key {
            EditKey::Insert(enabled) => {
                let changed = self.insert != enabled;
                self.insert = enabled;
                return Ok(changed);
            }
            EditKey::Home => screen.set_cursor(first_input(screen).unwrap_or(0)),
            EditKey::Tab => screen.set_cursor(next_input(screen, cursor).unwrap_or(0)),
            EditKey::BackTab => screen.set_cursor(previous_input(screen, region, cursor)),
            EditKey::Left => screen.set_cursor(before_cursor(screen, cursor)),
            EditKey::Right => {
                let step = if screen.cell_kinds()[usize::from(cursor)] == CellKind::DbcsLead {
                    2
                } else {
                    1
                };
                screen.set_cursor(position(screen, cursor, step))
            }
            EditKey::Up => screen.set_cursor(position(
                screen,
                cursor,
                -i32::from(screen.dimensions().columns()),
            )),
            EditKey::Down => screen.set_cursor(position(
                screen,
                cursor,
                i32::from(screen.dimensions().columns()),
            )),
            EditKey::NewLine => {
                let columns = screen.dimensions().columns();
                let start = position(screen, cursor - cursor % columns, i32::from(columns));
                let next = if Region::at(screen, start).writable(screen, start) {
                    start
                } else {
                    next_input(screen, position(screen, start, -1)).unwrap_or(start)
                };
                screen.set_cursor(next)
            }
            EditKey::EraseInput => {
                let changed = screen.clear_input();
                screen.set_cursor(first_input(screen).unwrap_or(0));
                return Ok(changed || cursor != screen.cursor());
            }
            EditKey::Dup | EditKey::FieldMark => {
                let single =
                    self.put_control(screen, if key == EditKey::Dup { 0x1c } else { 0x1e })?;
                if key == EditKey::Dup && single {
                    screen.set_cursor(next_input(screen, cursor).unwrap_or(screen.cursor()));
                }
                return Ok(true);
            }
            EditKey::Backspace | EditKey::Erase | EditKey::Delete | EditKey::EraseEof => {
                return delete(screen, region, cursor, key);
            }
        };
        Ok(screen.cursor() != cursor)
    }
}

pub(super) fn next_input(screen: &Screen, from: u16) -> Option<u16> {
    (0..screen.dimensions().cells()).find_map(|offset| {
        let attribute = position(screen, from, i32::from(offset));
        input_start(screen, attribute)
    })
}

fn first_input(screen: &Screen) -> Option<u16> {
    (0..screen.dimensions().cells()).find_map(|at| input_start(screen, at))
}

fn input_start(screen: &Screen, attribute: u16) -> Option<u16> {
    let field = screen.attribute_at(attribute)?;
    let start = screen.next_position(attribute);
    if field.is_protected() || screen.attribute_at(start).is_some() {
        return None;
    }
    Some(start)
}

fn previous_input(screen: &Screen, region: Region, cursor: u16) -> u16 {
    if cursor != region.start && region.writable(screen, cursor) {
        return region.start;
    }
    let from = region.owner().unwrap_or(cursor);
    (1..=screen.dimensions().cells())
        .find_map(|offset| input_start(screen, position(screen, from, -i32::from(offset))))
        .unwrap_or(0)
}

fn before_cursor(screen: &Screen, cursor: u16) -> u16 {
    let previous = position(screen, cursor, -1);
    if screen.cell_kinds()[usize::from(previous)] == CellKind::DbcsTrail {
        position(screen, previous, -1)
    } else {
        previous
    }
}

/// The normal ACS Backspace removes the previous glyph and shifts the remaining
/// field. Erase clears the previous glyph's slots without shifting later text.
fn delete(
    screen: &mut Screen,
    region: Region,
    cursor: u16,
    key: EditKey,
) -> Result<bool, EditReason> {
    if !region.writable(screen, cursor) {
        return Err(EditReason::Protected);
    }
    let backward = matches!(key, EditKey::Backspace | EditKey::Erase);
    if backward && cursor == region.start {
        return Ok(false);
    }
    let kinds = screen.cell_kinds();
    let target = if backward {
        position(screen, cursor, -1)
    } else {
        cursor
    };
    let kind = kinds[usize::from(target)];
    if key == EditKey::Delete && kind == CellKind::DbcsTrail {
        return Err(EditReason::InvalidGlyphBoundary);
    }
    let (mut at, mut width) = if key == EditKey::EraseEof
        && matches!(
            kind,
            CellKind::ShiftOut | CellKind::ShiftIn | CellKind::IncompleteDbcs
        ) {
        (target, 1)
    } else {
        glyph(screen, &kinds, target)?
    };
    if !region.writable(screen, at) {
        return Err(EditReason::InvalidGlyphBoundary);
    }
    let mut available = region.remaining(screen, at);
    let before = position(screen, at, -1);
    if width == 2
        && kinds[usize::from(at)] == CellKind::DbcsLead
        && kinds[usize::from(before)] == CellKind::ShiftOut
        && (key == EditKey::EraseEof
            || kinds[usize::from(position(screen, at, 2))] == CellKind::ShiftIn)
    {
        at = before;
        width += 2;
        available = region.remaining(screen, at);
    }
    if key == EditKey::EraseEof {
        width = available;
    }
    if width > available {
        return Err(EditReason::InvalidGlyphBoundary);
    }

    let shift_tail = matches!(key, EditKey::Delete | EditKey::Backspace);
    let closing = key == EditKey::EraseEof && inside_shift(screen, region, &kinds, at);
    let clear_from = if closing && kinds[usize::from(at)] == CellKind::ShiftIn {
        1
    } else {
        0
    };
    let count = if shift_tail { available } else { width };
    let changed = (clear_from..count).any(|offset| {
        let current = data(screen, position(screen, at, i32::from(offset)));
        current.byte != 0 || current.graphic
    });
    if changed {
        if shift_tail {
            for offset in 0..available - width {
                let from = position(screen, at, i32::from(offset + width));
                let into = position(screen, at, i32::from(offset));
                screen.replace_data(into, data(screen, from));
            }
            let tail = position(screen, at, i32::from(available - width));
            clear_data(screen, tail, width);
        } else {
            clear_data(screen, at, width);
            if closing {
                let old = data(screen, at);
                screen.replace_data(at, Data { byte: SI, ..old });
            }
        }
        screen.mark_modified(region.owner());
    }
    if backward || key == EditKey::Delete {
        screen.set_cursor(at);
    }
    Ok(changed || screen.cursor() != cursor)
}

fn inside_shift(screen: &Screen, region: Region, kinds: &[CellKind], at: u16) -> bool {
    if kinds[usize::from(at)] == CellKind::ShiftOut {
        return false;
    }
    let before = region.length - region.remaining(screen, at);
    (1..=before)
        .find_map(
            |offset| match kinds[usize::from(position(screen, at, -i32::from(offset)))] {
                CellKind::ShiftOut => Some(true),
                CellKind::ShiftIn => Some(false),
                _ => None,
            },
        )
        .unwrap_or(false)
}

fn glyph(screen: &Screen, kinds: &[CellKind], target: u16) -> Result<(u16, u16), EditReason> {
    match kinds[usize::from(target)] {
        CellKind::DbcsLead => Ok((target, 2)),
        CellKind::DbcsTrail => Ok((position(screen, target, -1), 2)),
        CellKind::Single | CellKind::Graphic => Ok((target, 1)),
        CellKind::ShiftOut
            if kinds[usize::from(screen.next_position(target))] == CellKind::ShiftIn =>
        {
            Ok((target, 2))
        }
        _ => Err(EditReason::InvalidGlyphBoundary),
    }
}
