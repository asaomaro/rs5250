//! The presentation space keeps physical bytes for host reads and projects a
//! separate masked display. Field ownership and DBCS use circular buffer positions.

mod attributes;
mod graphic;
mod layout;
mod projection;
mod write;

use std::fmt;
use ts5250_ebcdic::{Codec, CodecError, codec_for_ccsid};
use zeroize::Zeroize;

use crate::geometry::{Dimensions, Model};

pub use attributes::{Display, ExtendedAttributes, FieldAttributes};
pub use projection::{Cell, CellKind, Snapshot};

/// Field format is the 3270 default after Erase/Reset.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum ReplyMode {
    #[default]
    Field,
    ExtendedField,
    Character {
        attributes: Box<[u8]>,
    },
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Data {
    pub(crate) byte: u8,
    pub(crate) attributes: ExtendedAttributes,
    pub(crate) graphic: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Slot {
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
    pub(crate) write_address: u16,
    pub(crate) keyboard_locked: bool,
    pub(crate) aid: u8,
    pub(crate) query_pending: bool,
    pub(crate) reply_mode: ReplyMode,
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
            write_address: 0,
            keyboard_locked: true,
            aid: 0x60,
            query_pending: false,
            reply_mode: ReplyMode::Field,
            codec,
            slots: vec![Slot::default(); usize::from(dimensions.cells())],
        })
    }

    pub fn dimensions(&self) -> Dimensions {
        self.dimensions
    }

    pub(crate) fn alternate_dimensions(&self) -> Dimensions {
        self.model.alternate()
    }

    pub(crate) fn ccsid(&self) -> u32 {
        self.codec.ccsid()
    }

    pub(crate) fn slots(&self) -> &[Slot] {
        &self.slots
    }

    pub fn cursor(&self) -> u16 {
        self.cursor
    }

    pub fn keyboard_locked(&self) -> bool {
        self.keyboard_locked
    }

    pub fn reply_mode(&self) -> &ReplyMode {
        &self.reply_mode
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
        self.erase_contents();
    }

    pub(crate) fn erase_contents(&mut self) {
        self.cursor = 0;
        self.write_address = 0;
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
        let field_index = self.field_index(position)?;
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
    fn field_index(&self, position: u16) -> Option<usize> {
        let index = usize::from(position);
        let before = self.slots.get(..=index)?;
        before.iter().rposition(is_attribute).or_else(|| {
            self.slots[index + 1..]
                .iter()
                .rposition(is_attribute)
                .map(|offset| index + 1 + offset)
        })
    }
}

fn is_attribute(slot: &Slot) -> bool {
    matches!(slot, Slot::Field(_))
}

#[cfg(test)]
mod tests;
