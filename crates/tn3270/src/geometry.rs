//! Model dimensions and the two address forms used by the fixed display surface.

/// Display model selects the alternate dimensions. Every model starts at 24 × 80.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Model {
    #[default]
    Two,
    Three,
    Four,
    Five,
}

impl Model {
    pub const fn alternate(self) -> Dimensions {
        match self {
            Self::Two => Dimensions::PRIMARY,
            Self::Three => Dimensions {
                rows: 32,
                columns: 80,
            },
            Self::Four => Dimensions {
                rows: 43,
                columns: 80,
            },
            Self::Five => Dimensions {
                rows: 27,
                columns: 132,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Dimensions {
    rows: u16,
    columns: u16,
}

impl Dimensions {
    pub const PRIMARY: Self = Self {
        rows: 24,
        columns: 80,
    };

    pub const fn rows(self) -> u16 {
        self.rows
    }

    pub const fn columns(self) -> u16 {
        self.columns
    }

    pub const fn cells(self) -> u16 {
        self.rows * self.columns
    }

    /// Convert zero-based row and column to a physical buffer position.
    pub const fn position(self, row: u16, column: u16) -> Option<u16> {
        if row < self.rows && column < self.columns {
            Some(row * self.columns + column)
        } else {
            None
        }
    }

    /// Convert a valid physical buffer position to zero-based row and column.
    pub const fn coordinates(self, position: u16) -> Option<(u16, u16)> {
        if position < self.cells() {
            Some((position / self.columns, position % self.columns))
        } else {
            None
        }
    }

    /// ACS DS3270 uses an eight-bit low byte for binary addresses (F4).
    pub const fn decode_address(self, [high, low]: [u8; 2]) -> Option<u16> {
        let position = if high & 0xc0 == 0 {
            u16::from_be_bytes([high, low])
        } else {
            ((high & 0x3f) as u16) << 6 | (low & 0x3f) as u16
        };
        if position < self.cells() {
            Some(position)
        } else {
            None
        }
    }

    /// Encode a position in coded form. All supported dimensions fit within 12 bits.
    pub const fn encode_address(self, position: u16) -> Option<[u8; 2]> {
        if position >= self.cells() {
            return None;
        }
        Some([
            coded_six((position >> 6) as u8),
            coded_six((position & 0x3f) as u8),
        ])
    }
}

pub(crate) const fn coded_six(value: u8) -> u8 {
    let prefix = match value {
        1..=9 | 17..=25 | 34..=41 | 48..=57 => 0xc0,
        _ => 0x40,
    };
    prefix | value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternate_dimensions_and_coordinates_stay_within_the_selected_model() {
        for (model, rows, columns) in [
            (Model::Two, 24, 80),
            (Model::Three, 32, 80),
            (Model::Four, 43, 80),
            (Model::Five, 27, 132),
        ] {
            let dimensions = model.alternate();
            assert_eq!((dimensions.rows(), dimensions.columns()), (rows, columns));
            let last = dimensions.cells() - 1;
            assert_eq!(dimensions.coordinates(last), Some((rows - 1, columns - 1)));
            assert_eq!(dimensions.position(rows - 1, columns - 1), Some(last));
            assert_eq!(dimensions.position(0, columns), None);
            assert_eq!(dimensions.position(rows, 0), None);
            assert_eq!(dimensions.coordinates(last + 1), None);
            assert_eq!(dimensions.encode_address(last + 1), None);
        }
    }

    #[test]
    fn acs_coded_and_binary_addresses_reach_the_same_cell() {
        let dimensions = Dimensions::PRIMARY;
        assert_eq!(dimensions.decode_address([0xc6, 0x40]), Some(384));
        assert_eq!(dimensions.decode_address([0x01, 0x80]), Some(384));
        assert_eq!(dimensions.encode_address(384), Some([0xc6, 0x40]));
        assert_eq!(dimensions.decode_address([7, 127]), Some(1919));
        assert_eq!(dimensions.decode_address([7, 128]), None);
        assert_eq!(Model::Five.alternate().decode_address([7, 128]), Some(1920));
    }

    #[test]
    fn coded_six_matches_the_graphical_byte_table() {
        let expected = [
            0x40, 0xc1, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0x4a, 0x4b, 0x4c, 0x4d,
            0x4e, 0x4f, 0x50, 0xd1, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0x5a, 0x5b,
            0x5c, 0x5d, 0x5e, 0x5f, 0x60, 0x61, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9,
            0x6a, 0x6b, 0x6c, 0x6d, 0x6e, 0x6f, 0xf0, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7,
            0xf8, 0xf9, 0x7a, 0x7b, 0x7c, 0x7d, 0x7e, 0x7f,
        ];
        assert_eq!(std::array::from_fn(|i| coded_six(i as u8)), expected);
        let dimensions = Model::Five.alternate();
        for position in 0..dimensions.cells() {
            let coded = dimensions.encode_address(position).unwrap();
            assert_eq!(dimensions.decode_address(coded), Some(position));
        }
    }
}
