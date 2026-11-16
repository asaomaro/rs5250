//! Native field metadata, from ACS Field5250::checkFieldLength/checkFieldValidity and FFT5250 facts.
//! Research F2/F6/F12 separates static shape from full editing and global progress resolution.
use super::{attributes::DisplayAttribute, error::ScreenError, geometry::Geometry};
use crate::protocol::constants::ffw;

/// Field character modes retain all eight wire meanings without implying completed editing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shift {
    Alpha,
    AlphaOnly,
    NumericShift,
    NumericOnly,
    Katakana,
    DigitsOnly,
    Io,
    SignedNumeric,
}

/// Preserve reserved bits while keeping flag interpretation in the owning field module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ffw(u16);
impl Ffw {
    /// Accept every raw bit pattern; reserved bits are host metadata, not malformed input.
    pub const fn new(raw: u16) -> Self {
        Self(raw)
    }
    /// Return the original metadata without discarding unrecognized bits.
    pub const fn raw(self) -> u16 {
        self.0
    }
    /// Close the three-bit mode vocabulary into exactly eight native variants.
    pub const fn shift(self) -> Shift {
        match self.0 & ffw::SHIFT_MASK {
            ffw::SHIFT_ALPHA => Shift::Alpha,
            ffw::SHIFT_ALPHA_ONLY => Shift::AlphaOnly,
            ffw::SHIFT_NUMERIC_SHIFT => Shift::NumericShift,
            ffw::SHIFT_NUMERIC_ONLY => Shift::NumericOnly,
            ffw::SHIFT_KATAKANA => Shift::Katakana,
            ffw::SHIFT_DIGITS_ONLY => Shift::DigitsOnly,
            ffw::SHIFT_IO => Shift::Io,
            _ => Shift::SignedNumeric,
        }
    }
    /// Bypass controls input eligibility independently of display visibility.
    pub const fn bypass(self) -> bool {
        self.0 & ffw::BYPASS != 0
    }
    /// Retain the host modification tag separately from field text.
    pub const fn modified(self) -> bool {
        self.0 & ffw::MDT != 0
    }
    /// Duplication permission is metadata, not an executed keyboard action.
    pub const fn dup_enabled(self) -> bool {
        self.0 & ffw::DUP_ENABLE != 0
    }
    /// Report the host auto-enter declaration without dispatching an AID.
    pub const fn auto_enter(self) -> bool {
        self.0 & ffw::AUTO_ENTER != 0
    }
    /// Report the explicit field-exit requirement for a later editor.
    pub const fn field_exit_required(self) -> bool {
        self.0 & ffw::FIELD_EXIT_REQUIRED != 0
    }
    /// Signed and right-adjusted fields require an exit even without the explicit exit bit (decisions D5).
    pub const fn requires_exit(self) -> bool {
        self.field_exit_required()
            || matches!(self.shift(), Shift::SignedNumeric)
            || self.right_adjust_zero_fill()
            || self.right_adjust_blank_fill()
    }
    /// Mandatory fill is an adjustment mode, distinct from mandatory entry.
    pub const fn mandatory_fill(self) -> bool {
        self.0 & ffw::ADJUST_MASK == ffw::ADJUST_MANDATORY_FILL
    }
    /// Keep adjustment semantics in the field owner rather than consumer bit tests.
    pub const fn right_adjust_zero_fill(self) -> bool {
        self.0 & ffw::ADJUST_MASK == ffw::ADJUST_RIGHT_ZERO
    }
    /// Blank fill is distinct from zero fill despite both requiring field exit.
    pub const fn right_adjust_blank_fill(self) -> bool {
        self.0 & ffw::ADJUST_MASK == ffw::ADJUST_RIGHT_BLANK
    }
    /// Monocase remains declarative; static validation must not silently uppercase input.
    pub const fn monocase(self) -> bool {
        self.0 & ffw::MONOCASE != 0
    }
    /// Mandatory entry is distinct from mandatory fill in adjustment bits.
    pub const fn mandatory_enter(self) -> bool {
        self.0 & ffw::MANDATORY_ENTER != 0
    }
    /// Preserve every three-bit adjustment value rather than normalizing reserved combinations.
    pub const fn adjust(self) -> u8 {
        (self.0 & ffw::ADJUST_MASK) as u8
    }
}

/// Physical field modes do not derive from the Unicode width of their current text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbcsType {
    None,
    Only,
    Pure,
    Either,
    Open,
}

/// Chain position is metadata; complete chain/editing behavior is deferred to its consumer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContinuedSegment {
    None,
    First,
    Middle,
    Last,
}

/// Unicode field encoding is independent of the optional native return-byte constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnicodeField {
    pub ccsid: u16,
}

/// Host-byte checksum selection carries no text or mutable checksum state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelfCheck {
    Mod10,
    Mod11,
}

/// Native progression preserves explicit target-zero presence (FCW8800, decisions D7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progression {
    None,
    Sequential,
    To(usize),
}

/// Native construction input contains only metadata; no duplicated field content or stored IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldSpec {
    pub start: usize,
    pub len: usize,
    /// Current input occupation is separate from the immutable declared display length.
    pub input_len: usize,
    pub ffw: Ffw,
    pub attribute: DisplayAttribute,
    pub dbcs: DbcsType,
    pub continued: ContinuedSegment,
    /// One-based index in the eventual screen's standard field list.
    pub progress: Progression,
    pub unicode: Option<UnicodeField>,
    /// FCW92/93 selects Unicode READ return bytes; plain Host-field READ ignores it (native-display-input F37/D15).
    pub max_return_bytes: Option<u16>,
    pub self_check: Option<SelfCheck>,
}
impl FieldSpec {
    /// Retained metadata must remain representable and inside its plane, not satisfy fresh-field rules (20261115-native-display-datastream D4).
    pub fn validate_shape(&self, geometry: &Geometry) -> Result<(), ScreenError> {
        self.validate_physical_shape(geometry.len())
    }
    /// Datastream global tables may refer to visited inactive cells; creation and public Screen remain geometry-bounded.
    pub(crate) fn validate_physical_shape(&self, physical: usize) -> Result<(), ScreenError> {
        let end = self
            .start
            .checked_add(self.len)
            .ok_or(ScreenError::InvalidField)?;
        if self.input_len == 0
            || self.input_len > self.len
            || self.len == 0
            || self.start >= physical
            || end > physical
            || self.progress == Progression::To(0)
        {
            return Err(ScreenError::InvalidField);
        }
        if let Some(unicode) = self.unicode
            && unicode.ccsid == 0
        {
            return Err(ScreenError::InvalidField);
        }
        if self.max_return_bytes == Some(0) {
            return Err(ScreenError::InvalidField);
        }
        Ok(())
    }
    /// Fresh fields additionally obey ACS length and continued-row rules; later FFW updates may retain old lengths.
    pub fn validate_for_creation(&self, geometry: &Geometry) -> Result<(), ScreenError> {
        self.validate_shape(geometry)?;
        let valid_dbcs = match self.dbcs {
            DbcsType::Only | DbcsType::Either => self.len >= 4 && self.len.is_multiple_of(2),
            DbcsType::Pure => self.len >= 2 && self.len.is_multiple_of(2),
            DbcsType::None | DbcsType::Open => true,
        };
        if !valid_dbcs
            || (self.ffw.shift() == Shift::SignedNumeric && self.len < 2)
            // Field5250 length checks give DBCS geometry priority over checksum length (20261115-native-screen-model D5).
            || (matches!(self.dbcs, DbcsType::None | DbcsType::Open)
                && self.self_check.is_some() && self.len > 33)
        {
            return Err(ScreenError::InvalidField);
        }
        let end = self.start + self.len;
        if self.continued != ContinuedSegment::None
            && self.start / geometry.cols() != (end - 1) / geometry.cols()
        {
            return Err(ScreenError::InvalidField);
        }
        Ok(())
    }
}
