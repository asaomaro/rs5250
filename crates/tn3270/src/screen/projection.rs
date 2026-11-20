use std::fmt;
use ts5250_ebcdic::{Codec, SI, SO};

use super::{Data, Display, ExtendedAttributes, FieldAttributes, Screen, Slot, is_attribute};
use crate::geometry::Dimensions;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CellKind {
    #[default]
    Single,
    Field,
    Graphic,
    ShiftOut,
    ShiftIn,
    DbcsLead,
    DbcsTrail,
    IncompleteDbcs,
    Hidden,
}

/// A display cell contains a Unicode scalar only when it is visible.
/// Hidden data uses one shape even when it contains shift controls or GE.
#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub struct Cell {
    pub kind: CellKind,
    pub character: Option<char>,
    pub display: Display,
    pub protected: bool,
    pub attributes: ExtendedAttributes,
}

impl fmt::Debug for Cell {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Cell").finish_non_exhaustive()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct Snapshot {
    pub dimensions: Dimensions,
    pub cursor: u16,
    pub cells: Vec<Cell>,
}

impl fmt::Debug for Snapshot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Snapshot")
            .field("dimensions", &self.dimensions)
            .field("cursor", &self.cursor)
            .finish_non_exhaustive()
    }
}

impl Screen {
    /// Project physical cells in row-major order. The traversal starts at a
    /// real field or shift boundary so runs can cross either kind of line end.
    pub fn snapshot(&self) -> Snapshot {
        let mut cells = vec![Cell::default(); self.slots.len()];
        let length = self.slots.len();
        let start = projection_start(&self.slots);
        let mut field = FieldAttributes::default();
        let mut shifted = false;
        let mut lead = None;
        for offset in 0..length {
            let index = (start + offset) % length;
            let data = match self.slots[index] {
                Slot::Field(attributes) => {
                    field = attributes;
                    shifted = false;
                    lead = None;
                    cells[index].kind = CellKind::Field;
                    continue;
                }
                Slot::Data(data) => data,
            };
            let display = field.display();
            let protected = field.is_protected();
            if display == Display::Hidden {
                // Mask the entire field before decoding or projecting character attributes.
                cells[index] = Cell {
                    kind: CellKind::Hidden,
                    display,
                    protected,
                    ..Cell::default()
                };
                continue;
            }
            let attributes = data.attributes.inherited_from(field.extended);
            let mut cell = Cell {
                kind: CellKind::Single,
                character: None,
                display,
                protected,
                attributes,
            };
            if is_graphic(data, attributes) {
                lead = None;
                cell.kind = CellKind::Graphic;
                cell.character = super::graphic::decode(data.byte);
            } else if let Some(shift) = shift_control(data, attributes) {
                lead = None;
                shifted = self.codec.is_dbcs() && shift == CellKind::ShiftOut;
                cell.kind = shift;
            } else if self.codec.is_dbcs() && (shifted || attributes.is_dbcs()) {
                if let Some((first_index, first_byte)) = lead.take() {
                    let first: &mut Cell = &mut cells[first_index];
                    first.kind = CellKind::DbcsLead;
                    first.character = pair(first_byte, data.byte)
                        .then(|| self.codec.decode_dbcs_pair(first_byte, data.byte))
                        .flatten()
                        .and_then(char::from_u32);
                    cell.kind = CellKind::DbcsTrail;
                } else {
                    lead = Some((index, data.byte));
                    cell.kind = CellKind::IncompleteDbcs;
                }
            } else {
                lead = None;
                cell.character = single_character(self.codec, data.byte);
            }
            cells[index] = cell;
        }
        Snapshot {
            dimensions: self.dimensions,
            cursor: self.cursor,
            cells,
        }
    }
}

fn projection_start(slots: &[Slot]) -> usize {
    if let Some(index) = slots.iter().position(is_attribute) {
        return index;
    }
    if let Some(index) = slots.iter().position(
        |slot| matches!(slot, Slot::Data(data) if shift_control(*data, data.attributes).is_some()),
    ) {
        return index;
    }
    slots
        .iter()
        .position(
            |slot| matches!(slot, Slot::Data(data) if data.graphic || !data.attributes.is_dbcs()),
        )
        .unwrap_or(0)
}

fn is_graphic(data: Data, effective: ExtendedAttributes) -> bool {
    data.graphic || effective.charset == 0xf1
}

fn shift_control(data: Data, effective: ExtendedAttributes) -> Option<CellKind> {
    if is_graphic(data, effective) {
        return None;
    }
    match data.byte {
        SO => Some(CellKind::ShiftOut),
        SI => Some(CellKind::ShiftIn),
        _ => None,
    }
}

fn single_character(codec: Codec, byte: u8) -> Option<char> {
    // ACS PS3270 uses visible symbols for the host's DUP and Field Mark codes (F5).
    match byte {
        0x1c => Some('*'),
        0x1e => Some(';'),
        _ => char::from_u32(codec.decode_byte(byte)).filter(|character| !character.is_control()),
    }
}

fn pair(first: u8, second: u8) -> bool {
    (0x40..=0xfe).contains(&first) && (0x40..=0xfe).contains(&second)
}
