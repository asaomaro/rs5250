use std::fmt;
use ts5250_ebcdic::Codec;

use super::{Display, ExtendedAttributes, Field, Screen, Slot};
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
    pub fields: Vec<Field>,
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
    /// Project physical cells in row-major order. Field ownership starts with
    /// the final field when its data wraps onto the first row.
    pub fn snapshot(&self) -> Snapshot {
        let kinds = self.cell_kinds();
        let mut cells = Vec::with_capacity(self.slots.len());
        // The receive budget counts at most one field per physical slot.
        // An incremental Vec growth could reserve more slots than that bound.
        let field_count = kinds
            .iter()
            .filter(|&&kind| kind == CellKind::Field)
            .count();
        let mut fields: Vec<Field> = Vec::with_capacity(field_count);
        let mut field = self
            .field_at(0)
            .map_or_else(Default::default, |field| field.attributes);
        for (index, kind) in kinds.into_iter().enumerate() {
            let data = match self.slots[index] {
                Slot::Field(attributes) => {
                    field = attributes;
                    let position = index as u16;
                    if let Some(previous) = fields.last_mut() {
                        previous.length = position - previous.position - 1;
                    }
                    fields.push(Field {
                        position,
                        length: 0,
                        attributes,
                    });
                    cells.push(Cell {
                        kind: CellKind::Field,
                        ..Cell::default()
                    });
                    continue;
                }
                Slot::Data(data) => data,
            };
            let display = field.display();
            let protected = field.is_protected();
            if display == Display::Hidden {
                // Mask before publishing position roles, attributes, or characters.
                cells.push(Cell {
                    kind: CellKind::Hidden,
                    display,
                    protected,
                    ..Cell::default()
                });
                continue;
            }

            let character = match kind {
                CellKind::Single => single_character(self.codec, data.byte),
                CellKind::Graphic => super::graphic::decode(data.byte),
                CellKind::DbcsLead => {
                    let next = (index + 1) % self.slots.len();
                    let Slot::Data(second) = self.slots[next] else {
                        unreachable!("a DBCS pair cannot include a field attribute");
                    };
                    match (data.byte, second.byte) {
                        (0, 0x1c) => Some('＊'),
                        (0, 0x1e) => Some('；'),
                        (first, second) if pair(first, second) => self
                            .codec
                            .decode_dbcs_pair(first, second)
                            .and_then(char::from_u32),
                        _ => None,
                    }
                }
                _ => None,
            };
            cells.push(Cell {
                kind,
                character,
                display,
                protected,
                attributes: data.attributes.inherited_from(field.extended),
            });
        }
        if let Some(first) = fields.first().map(|field| field.position) {
            let last = fields.last_mut().expect("there is a first field");
            last.length = self.dimensions.cells() - last.position - 1 + first;
        }
        Snapshot {
            dimensions: self.dimensions,
            cursor: self.cursor,
            cells,
            fields,
        }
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
