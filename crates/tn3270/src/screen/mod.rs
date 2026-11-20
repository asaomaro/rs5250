//! The presentation space keeps physical bytes for host reads and projects a
//! separate masked display. Field ownership and DBCS use circular buffer positions.

mod attributes;
mod graphic;
mod projection;

use std::fmt;
use ts5250_ebcdic::{Codec, CodecError, codec_for_ccsid};
use zeroize::Zeroize;

use crate::geometry::{Dimensions, Model};

pub use attributes::{Display, ExtendedAttributes, FieldAttributes};
pub use projection::{Cell, CellKind, Snapshot};

#[derive(Clone, Copy, Default)]
struct Data {
    byte: u8,
    attributes: ExtendedAttributes,
    graphic: bool,
}

#[derive(Clone, Copy)]
enum Slot {
    Data(Data),
    Field(FieldAttributes),
}

impl Default for Slot {
    fn default() -> Self {
        Self::Data(Data::default())
    }
}

impl Zeroize for Slot {
    fn zeroize(&mut self) {
        if let Self::Data(data) = self {
            data.byte.zeroize();
        }
        *self = Self::default();
    }
}

/// Size selection is independent of the negotiated terminal model.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Size {
    #[default]
    Primary,
    Alternate,
}

/// The attribute occupies one physical cell. Data starts in the following cell
/// and can wrap before reaching the next attribute.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Field {
    pub position: u16,
    pub length: u16,
    pub attributes: FieldAttributes,
}

#[derive(Clone)]
pub struct Screen {
    model: Model,
    size: Size,
    dimensions: Dimensions,
    cursor: u16,
    codec: Codec,
    slots: Vec<Slot>,
}

impl fmt::Debug for Screen {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Screen")
            .field("model", &self.model)
            .field("size", &self.size)
            .field("dimensions", &self.dimensions)
            .field("cursor", &self.cursor)
            .field("ccsid", &self.codec.ccsid())
            .finish_non_exhaustive()
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.slots.zeroize();
    }
}

impl Screen {
    /// Start with an unformatted primary screen and the session's code page.
    pub fn new(model: Model, ccsid: u32) -> Result<Self, CodecError> {
        let codec = codec_for_ccsid(ccsid)?;
        let dimensions = Dimensions::PRIMARY;
        Ok(Self {
            model,
            size: Size::Primary,
            dimensions,
            cursor: 0,
            codec,
            slots: vec![Slot::default(); usize::from(dimensions.cells())],
        })
    }

    pub fn dimensions(&self) -> Dimensions {
        self.dimensions
    }

    pub fn cursor(&self) -> u16 {
        self.cursor
    }

    /// Move the cursor only when the target fits the current dimensions.
    pub fn set_cursor(&mut self, position: u16) -> bool {
        if position >= self.dimensions.cells() {
            return false;
        }
        self.cursor = position;
        true
    }

    /// Erase/Write selects a size and clears the old buffer and cursor together.
    pub fn erase(&mut self, size: Size) {
        self.size = size;
        self.dimensions = match size {
            Size::Primary => Dimensions::PRIMARY,
            Size::Alternate => self.model.alternate(),
        };
        self.cursor = 0;
        self.slots.zeroize();
        self.slots
            .resize(usize::from(self.dimensions.cells()), Slot::default());
    }

    /// Write one physical slot. A host byte may replace a field attribute.
    pub fn write_data(
        &mut self,
        position: u16,
        byte: u8,
        attributes: ExtendedAttributes,
        graphic: bool,
    ) -> bool {
        self.write(
            position,
            Slot::Data(Data {
                byte,
                attributes,
                graphic,
            }),
        )
    }

    /// Place the field definition in the slot that marks the start of its range.
    pub fn write_field(&mut self, position: u16, attributes: FieldAttributes) -> bool {
        self.write(position, Slot::Field(attributes))
    }

    fn write(&mut self, position: u16, value: Slot) -> bool {
        let Some(slot) = self.slots.get_mut(usize::from(position)) else {
            return false;
        };
        *slot = value;
        true
    }

    /// Locate the owning field by searching backward through at most one screen.
    pub fn field_at(&self, position: u16) -> Option<Field> {
        let index = usize::from(position);
        let before = self.slots.get(..=index)?;
        let field_index = before.iter().rposition(is_attribute).or_else(|| {
            self.slots[index + 1..]
                .iter()
                .rposition(is_attribute)
                .map(|i| i + index + 1)
        })?;
        let Slot::Field(attributes) = self.slots[field_index] else {
            unreachable!("field lookup returned an attribute position");
        };
        let length = self.slots[field_index + 1..]
            .iter()
            .chain(self.slots[..field_index].iter())
            .take_while(|slot| !is_attribute(slot))
            .count();
        Some(Field {
            position: field_index as u16,
            length: length as u16,
            attributes,
        })
    }
}

fn is_attribute(slot: &Slot) -> bool {
    matches!(slot, Slot::Field(_))
}

#[cfg(test)]
mod tests;
