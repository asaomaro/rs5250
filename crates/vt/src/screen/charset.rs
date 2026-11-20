//! DEC G0/G1 designators and symbols, from the VT220 reference (research F4).

#[derive(Clone, Copy, Default)]
pub(super) enum Charset {
    #[default]
    Ascii,
    British,
    Graphics,
}

impl Charset {
    pub(super) fn designated(byte: u8) -> Self {
        match byte {
            b'0' => Self::Graphics,
            b'A' => Self::British,
            _ => Self::Ascii,
        }
    }

    pub(super) fn map(self, scalar: char) -> char {
        match self {
            Self::British if scalar == '#' => '£',
            Self::Graphics if ('_'..='~').contains(&scalar) => {
                GRAPHICS[scalar as usize - usize::from(b'_')]
            }
            _ => scalar,
        }
    }
}

const GRAPHICS: [char; 32] = [
    ' ', '◆', '▒', '␉', '␌', '␍', '␊', '°', '±', '␤', '␋', '┘', '┐', '┌', '└', '┼', '⎺', '⎻', '─',
    '⎼', '⎽', '├', '┤', '┴', '┬', '│', '≤', '≥', 'π', '≠', '£', '·',
];
