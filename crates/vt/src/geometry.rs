use std::fmt;

pub const MAX_ROWS: u16 = 256;
pub const MAX_COLUMNS: u16 = 512;
pub const MAX_CELLS: usize = 65_536;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidSize;

impl fmt::Display for InvalidSize {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        output.write_str("VT screen dimensions exceed their supported range")
    }
}

impl std::error::Error for InvalidSize {}

/// A size that fits both the presentation budget and a Telnet NAWS value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Size {
    rows: u16,
    columns: u16,
}

impl Size {
    pub const STANDARD: Self = Self {
        rows: 24,
        columns: 80,
    };

    pub const fn new(rows: u16, columns: u16) -> Result<Self, InvalidSize> {
        if rows == 0
            || rows > MAX_ROWS
            || columns == 0
            || columns > MAX_COLUMNS
            || rows as usize * columns as usize > MAX_CELLS
        {
            return Err(InvalidSize);
        }
        Ok(Self { rows, columns })
    }

    pub const fn rows(self) -> u16 {
        self.rows
    }

    pub const fn columns(self) -> u16 {
        self.columns
    }

    pub const fn cells(self) -> usize {
        self.rows as usize * self.columns as usize
    }
}

impl Default for Size {
    fn default() -> Self {
        Self::STANDARD
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_limits_and_the_cell_product_are_enforced() {
        for (rows, columns, cells) in [(1, 1, 1), (256, 256, 65_536), (128, 512, 65_536)] {
            assert_eq!(Size::new(rows, columns).unwrap().cells(), cells);
        }
        for (rows, columns) in [(0, 80), (24, 0), (257, 1), (1, 513), (129, 512), (256, 257)] {
            assert_eq!(Size::new(rows, columns), Err(InvalidSize));
        }
    }
}
