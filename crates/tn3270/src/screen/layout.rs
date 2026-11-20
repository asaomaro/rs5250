//! Classify physical slots before decoding any display data. Editing and
//! painting share the same DBCS alignment, including across the buffer seam.

use ts5250_ebcdic::{SI, SO};

use super::{CellKind, Data, ExtendedAttributes, Screen, Slot, is_attribute};

impl Screen {
    /// RA interprets its operand at the destination, including an existing
    /// SO/SI run that a separate write or SBA can enter (research F4).
    pub(crate) fn repeat_uses_dbcs(&self, position: u16, active: ExtendedAttributes) -> bool {
        if active.charset == 0xf8 {
            return true;
        }
        let field = self.field_index(position);
        let index = usize::from(position);
        let inherited = field
            .and_then(|owner| self.attribute_at(owner as u16))
            .map_or_else(ExtendedAttributes::default, |field| field.extended);
        if active.inherited_from(inherited).is_dbcs() {
            return true;
        }
        if field == Some(index) {
            return false;
        }
        self.slots[..index]
            .iter()
            .rev()
            .chain(self.slots[index + 1..].iter().rev())
            .take_while(|slot| !is_attribute(slot))
            .find_map(|slot| match slot {
                Slot::Data(data) => shift_control(*data, data.attributes.inherited_from(inherited)),
                Slot::Field(_) => None,
            })
            == Some(CellKind::ShiftOut)
    }

    pub(crate) fn cell_kinds(&self) -> Vec<CellKind> {
        let mut kinds = vec![CellKind::Single; self.slots.len()];
        let length = self.slots.len();
        let start = traversal_start(&self.slots);
        let double_byte = self.codec.is_dbcs();
        let mut field = ExtendedAttributes::default();
        let mut shifted = false;
        let mut lead = None;
        for offset in 0..length {
            let index = (start + offset) % length;
            let data = match self.slots[index] {
                Slot::Field(attributes) => {
                    field = attributes.extended;
                    shifted = false;
                    lead = None;
                    kinds[index] = CellKind::Field;
                    continue;
                }
                Slot::Data(data) => data,
            };
            let effective = data.attributes.inherited_from(field);
            kinds[index] = if graphic(data, effective) {
                lead = None;
                CellKind::Graphic
            } else if let Some(shift) = shift_control(data, effective) {
                lead = None;
                shifted = double_byte && shift == CellKind::ShiftOut;
                shift
            } else if double_byte && (shifted || effective.is_dbcs()) {
                if let Some(first) = lead.take() {
                    kinds[first] = CellKind::DbcsLead;
                    CellKind::DbcsTrail
                } else {
                    lead = Some(index);
                    CellKind::IncompleteDbcs
                }
            } else {
                lead = None;
                CellKind::Single
            };
        }
        kinds
    }
}

pub(super) fn graphic(data: Data, effective: ExtendedAttributes) -> bool {
    data.graphic || effective.charset == 0xf1
}

fn shift_control(data: Data, effective: ExtendedAttributes) -> Option<CellKind> {
    if graphic(data, effective) {
        return None;
    }
    match data.byte {
        SO => Some(CellKind::ShiftOut),
        SI => Some(CellKind::ShiftIn),
        _ => None,
    }
}

fn traversal_start(slots: &[Slot]) -> usize {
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
