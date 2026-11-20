//! 3270 field and character attributes (ACS PS3270 and DS3270, research F4–F5).

const PROTECTED: u8 = 0x20;
const NUMERIC: u8 = 0x10;
const MODIFIED: u8 = 0x01;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Display {
    #[default]
    Normal,
    Detectable,
    Intensified,
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FieldAttributes {
    basic: u8,
    pub extended: ExtendedAttributes,
}

impl FieldAttributes {
    pub const fn new(basic: u8, extended: ExtendedAttributes) -> Self {
        Self {
            basic: basic & 0x3d,
            extended,
        }
    }

    pub const fn basic(self) -> u8 {
        self.basic
    }

    pub const fn is_protected(self) -> bool {
        self.basic & PROTECTED != 0
    }

    pub const fn is_numeric(self) -> bool {
        self.basic & NUMERIC != 0
    }

    pub const fn is_auto_skip(self) -> bool {
        self.is_protected() && self.is_numeric()
    }

    pub const fn is_modified(self) -> bool {
        self.basic & MODIFIED != 0
    }

    pub(super) fn reset_modified(&mut self) {
        self.basic &= !MODIFIED;
    }

    pub(super) fn set_modified(&mut self) {
        self.basic |= MODIFIED;
    }

    pub const fn display(self) -> Display {
        match self.basic & 0x0c {
            0x04 => Display::Detectable,
            0x08 => Display::Intensified,
            0x0c => Display::Hidden,
            _ => Display::Normal,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ExtendedAttributes {
    pub highlight: u8,
    pub foreground: u8,
    pub background: u8,
    pub charset: u8,
    pub input_control: u8,
}

impl ExtendedAttributes {
    pub(super) const fn inherited_from(self, field: Self) -> Self {
        Self {
            highlight: specified(self.highlight, field.highlight),
            foreground: specified(self.foreground, field.foreground),
            background: specified(self.background, field.background),
            charset: specified(self.charset, field.charset),
            input_control: specified(self.input_control, field.input_control),
        }
    }

    pub(super) const fn is_dbcs(self) -> bool {
        self.charset == 0xf8
    }
}

const fn specified(character: u8, field: u8) -> u8 {
    if character == 0 { field } else { character }
}
