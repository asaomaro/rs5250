use ts5250_ebcdic::{SI, SO};
use zeroize::Zeroizing;

use crate::screen::{CellKind, Data, Screen};

use super::{
    EditError, EditReason, Editor, MAX_INPUT_BYTES, Region, data, position, require_unlocked,
};

impl Editor {
    pub(crate) fn type_text(&self, screen: &mut Screen, text: &str) -> Result<usize, EditError> {
        require_unlocked(screen).map_err(|reason| EditError { reason, applied: 0 })?;
        if text.len() > MAX_INPUT_BYTES {
            return Err(EditError {
                reason: EditReason::Limit,
                applied: 0,
            });
        }
        let region = Region::at(screen, screen.cursor());
        let mut exhausted = false;
        let mut applied = 0;
        for character in text.chars() {
            if character.is_control() {
                return Err(EditError {
                    reason: EditReason::Encoding,
                    applied,
                });
            }
            if exhausted || Region::at(screen, screen.cursor()).owner() != region.owner() {
                return Err(EditError {
                    reason: EditReason::Full,
                    applied,
                });
            }
            let mut input = Zeroizing::new([0; 4]);
            let mut encoded = Zeroizing::new([0; 4]);
            let length = self
                .codec
                .encode_into(character.encode_utf8(&mut input[..]), &mut encoded[..])
                .map_err(|_| EditError {
                    reason: EditReason::Encoding,
                    applied,
                })?;
            let remaining = region.remaining(screen, screen.cursor());
            self.put_character(screen, region, &encoded[..length])
                .map_err(|reason| EditError { reason, applied })?;
            applied += 1;
            exhausted = region.remaining(screen, screen.cursor()) >= remaining;
        }
        Ok(applied)
    }

    /// ACS uses the host-plane pair [0, code] for control keys in a DBCS
    /// field. Only the single-byte DUP takes the additional Tab step (F5).
    pub(super) fn put_control(&self, screen: &mut Screen, byte: u8) -> Result<bool, EditReason> {
        let region = Region::at(screen, screen.cursor());
        let pure = region
            .field
            .is_some_and(|field| field.attributes.extended.charset == 0xf8);
        let has_pair = screen.dbcs_enabled()
            && screen.cell_kinds()[usize::from(screen.cursor())] == CellKind::DbcsLead;
        if pure || has_pair {
            self.put_character(screen, region, &[SO, 0, byte, SI])?;
            Ok(false)
        } else {
            self.put_character(screen, region, &[byte])?;
            Ok(true)
        }
    }

    fn put_character(
        &self,
        screen: &mut Screen,
        region: Region,
        encoded: &[u8],
    ) -> Result<(), EditReason> {
        let mut at = screen.cursor();
        if !region.writable(screen, at) {
            return Err(EditReason::Protected);
        }
        let attributes = region
            .field
            .map_or_else(Default::default, |field| field.attributes.extended);
        let pure = attributes.charset == 0xf8;
        let mixed = attributes.input_control == 1;
        let kinds = screen.cell_kinds();
        let current = kinds[usize::from(at)];
        let mut output = Zeroizing::new([0; 4]);
        let (width, keep_cursor_on_shift) = match encoded {
            [byte] if !pure => {
                if current == CellKind::ShiftIn {
                    at = screen.next_position(at);
                }
                output[0] = *byte;
                (1, false)
            }
            [SO, first, second, SI]
                if pure
                    || mixed
                    || (*first == 0
                        && matches!(*second, 0x1c | 0x1e)
                        && current == CellKind::DbcsLead) =>
            {
                match current {
                    CellKind::DbcsLead => {
                        output[..2].copy_from_slice(&[*first, *second]);
                        (2, false)
                    }
                    CellKind::ShiftIn if !pure => {
                        output[..3].copy_from_slice(&[*first, *second, SI]);
                        (if self.insert { 2 } else { 3 }, true)
                    }
                    _ if !pure => {
                        output.copy_from_slice(&[SO, *first, *second, SI]);
                        (4, true)
                    }
                    _ => return Err(EditReason::InvalidGlyphBoundary),
                }
            }
            _ => return Err(EditReason::FieldType),
        };
        let available = region.remaining(screen, at);
        if available < width {
            return Err(EditReason::Full);
        }
        if !self.insert {
            let touching = (0..width)
                .map(|offset| kinds[usize::from(position(screen, at, i32::from(offset)))]);
            let ordinary = || {
                touching
                    .clone()
                    .all(|kind| matches!(kind, CellKind::Single | CellKind::Graphic))
            };
            let valid = match (current, width) {
                (CellKind::DbcsLead, 2) => true,
                (CellKind::ShiftIn, 3) => touching
                    .skip(1)
                    .all(|kind| matches!(kind, CellKind::Single | CellKind::Graphic)),
                _ => ordinary(),
            };
            if !valid {
                return Err(EditReason::InvalidGlyphBoundary);
            }
        } else {
            let insertion_point = kinds[usize::from(at)];
            if matches!(
                insertion_point,
                CellKind::DbcsTrail | CellKind::IncompleteDbcs
            ) || (insertion_point == CellKind::ShiftOut && width != 1)
                || (insertion_point == CellKind::DbcsLead && width == 1)
            {
                return Err(EditReason::InvalidGlyphBoundary);
            }
            insert_gap(screen, at, available, width, &kinds)?;
        }

        for (offset, &byte) in output[..usize::from(width)].iter().enumerate() {
            let current = position(screen, at, offset as i32);
            let mut old = data(screen, current);
            // A typed scalar replaces APL rather than inheriting it (F5).
            // An explicit base set also overrides a containing APL field.
            if old.attributes.charset == 0xf1
                || (old.attributes.charset == 0 && attributes.charset == 0xf1)
            {
                old.attributes.charset = if attributes.charset == 0xf1 { 0xf0 } else { 0 };
            }
            screen.replace_data(
                current,
                Data {
                    byte,
                    graphic: false,
                    ..old
                },
            );
        }
        screen.mark_modified(region.owner());

        let keep_shift = keep_cursor_on_shift && !(self.insert && current == CellKind::ShiftIn);
        let mut next = position(screen, at, i32::from(width) - i32::from(keep_shift));
        if let Some(field) = screen.attribute_at(next) {
            next = if field.is_auto_skip() {
                super::movement::next_input(screen, next).unwrap_or(next)
            } else {
                screen.next_position(next)
            };
        }
        screen.set_cursor(next);
        Ok(())
    }
}

fn insert_gap(
    screen: &mut Screen,
    at: u16,
    available: u16,
    width: u16,
    kinds: &[CellKind],
) -> Result<(), EditReason> {
    let remaining = available - width;
    let stop = position(screen, at, i32::from(remaining));
    if kinds[usize::from(stop)] == CellKind::DbcsTrail {
        return Err(EditReason::InvalidGlyphBoundary);
    }
    if (remaining..available).any(|offset| {
        let value = data(screen, position(screen, at, i32::from(offset)));
        value.byte != 0 || value.graphic
    }) {
        return Err(EditReason::Full);
    }
    for offset in (0..remaining).rev() {
        let old = data(screen, position(screen, at, i32::from(offset)));
        let target = position(screen, at, i32::from(offset + width));
        screen.replace_data(target, old);
    }
    Ok(())
}
