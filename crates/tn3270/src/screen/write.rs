use super::{Data, FieldAttributes, Screen, Slot};

impl Screen {
    pub(crate) fn data_at(&self, position: u16) -> Option<Data> {
        match self.slots[usize::from(position)] {
            Slot::Data(data) => Some(data),
            Slot::Field(_) => None,
        }
    }

    pub(crate) fn replace_data(&mut self, position: u16, data: Data) {
        let slot = &mut self.slots[usize::from(position)];
        debug_assert!(matches!(slot, Slot::Data(_)));
        *slot = Slot::Data(data);
    }

    pub(crate) fn mark_modified(&mut self, field_position: Option<u16>) {
        if let Some(position) = field_position
            && let Slot::Field(field) = &mut self.slots[usize::from(position)]
        {
            field.set_modified();
        }
    }

    pub(crate) fn clear_input(&mut self) -> bool {
        let mut protected = self
            .field_index(0)
            .and_then(|index| self.attribute_at(index as u16))
            .is_some_and(FieldAttributes::is_protected);
        let mut changed = false;
        for position in 0..self.dimensions.cells() {
            match &mut self.slots[usize::from(position)] {
                Slot::Field(attributes) => {
                    protected = attributes.is_protected();
                    if !protected && attributes.is_modified() {
                        attributes.reset_modified();
                        changed = true;
                    }
                }
                Slot::Data(data) if !protected && (data.byte != 0 || data.graphic) => {
                    data.byte = 0;
                    data.graphic = false;
                    changed = true;
                }
                Slot::Data(_) => {}
            }
        }
        changed
    }

    pub(crate) fn dbcs_enabled(&self) -> bool {
        self.codec.is_dbcs()
    }

    pub(crate) fn next_position(&self, position: u16) -> u16 {
        (position + 1) % self.dimensions.cells()
    }

    pub(crate) fn attribute_at(&self, position: u16) -> Option<FieldAttributes> {
        match self.slots.get(usize::from(position))? {
            Slot::Field(attributes) => Some(*attributes),
            Slot::Data(_) => None,
        }
    }

    fn input_start(&self, index: u16) -> Option<u16> {
        let attributes = self.attribute_at(index)?;
        (!attributes.is_protected()).then(|| self.next_position(index))
    }

    pub(crate) fn reset_mdt(&mut self) {
        for slot in &mut self.slots {
            if let Slot::Field(attributes) = slot {
                attributes.reset_modified();
            }
        }
    }

    /// EUA preserves field definitions and skips protected data, even across the
    /// buffer seam. A full pass initializes protection from the preceding field.
    pub(crate) fn erase_unprotected(&mut self, start: u16, end: u16) {
        let mut protected = self
            .field_index(start)
            .and_then(|index| self.attribute_at(index as u16))
            .is_some_and(FieldAttributes::is_protected);
        let mut position = start;
        loop {
            let slot = &mut self.slots[usize::from(position)];
            match slot {
                Slot::Field(attributes) => protected = attributes.is_protected(),
                Slot::Data(_) if !protected => *slot = Slot::Data(Data::default()),
                Slot::Data(_) => {}
            }
            position = self.next_position(position);
            if position == end {
                break;
            }
        }
    }

    /// After ordinary data, PT nulls the remainder before moving to the next field.
    pub(crate) fn program_tab(&mut self, after_data: bool) {
        let start = self.write_address;
        if let Some(next) = self.input_start(start) {
            self.write_address = next;
            return;
        }
        if after_data && self.attribute_at(start).is_none() {
            for position in start..self.dimensions.cells() {
                let slot = &mut self.slots[usize::from(position)];
                if matches!(slot, Slot::Field(_)) {
                    break;
                }
                *slot = Slot::default();
            }
        }
        self.write_address = (start + 1..self.dimensions.cells())
            .find_map(|position| self.input_start(position))
            .unwrap_or(0);
    }
}
