//! ACS PS5250::checkSBCSField/checkDBCSField and Field5250::checkModulusField facts (research F9–F12).
//! Static character/form checks deliberately do not trim, uppercase, edit buffers or switch DBCS modes.
use super::{
    character_class::{is_alpha, is_digits, is_numeric},
    error::{ScreenError, ScreenResource as R},
    field::{DbcsType, FieldSpec, SelfCheck, Shift},
    limits::{Budget, ScreenLimits},
    model::Columns,
};
use ts5250_ebcdic::{
    LineEnding, codec_for_ccsid, encode_ccsid_text, is_pure_dbcs_ccsid, pure_dbcs_codec_for_ccsid,
};

/// Encoding form and physical occupancy are independent of the scalar's Unicode display width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterForm {
    Sbcs,
    Dbcs,
    Unicode { columns: Columns },
}
/// A reserved signed slot accepts only NUL until the caller explicitly permits a sign character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignPolicy {
    Reserved,
    Allow,
}

/// Check one scalar's static rules and representability, without claiming a complete editing operation.
/// Unicode READ owns max_return_bytes; this single-character rule does not enforce aggregate return length.
pub fn check_character_rules(
    field: &FieldSpec,
    relative_slot: usize,
    ch: char,
    form: CharacterForm,
    session_ccsid: u32,
    sign_policy: SignPolicy,
) -> Result<(), ScreenError> {
    if field.input_len == 0 || field.input_len > field.len {
        return Err(ScreenError::InvalidField);
    }
    if relative_slot >= field.input_len {
        return Err(ScreenError::InvalidPosition);
    }
    if field.ffw.bypass() {
        return Err(ScreenError::Protected);
    }
    if field.ffw.shift() == Shift::Io {
        return Err(ScreenError::KeyboardInput);
    }
    let allowed = match field.ffw.shift() {
        Shift::AlphaOnly => is_alpha(ch),
        Shift::NumericOnly => is_numeric(ch),
        Shift::DigitsOnly => is_digits(ch),
        Shift::SignedNumeric => {
            if relative_slot == field.input_len - 1 {
                ch == '\0' || (sign_policy == SignPolicy::Allow && matches!(ch, ' ' | '-'))
            } else {
                is_digits(ch)
            }
        }
        _ => true,
    };
    if !allowed {
        return Err(ScreenError::CharacterClass);
    }
    let columns = match form {
        CharacterForm::Sbcs => Columns::One,
        CharacterForm::Dbcs => Columns::Two,
        CharacterForm::Unicode { columns } => columns,
    };
    if field.input_len - relative_slot < columns.count() {
        return Err(ScreenError::InvalidPosition);
    }
    match (field.unicode, form) {
        (Some(unicode), CharacterForm::Unicode { columns }) => {
            if matches!(field.dbcs, DbcsType::Only | DbcsType::Pure) && columns == Columns::One {
                return Err(ScreenError::DbcsRequired);
            }
            // One scalar is encoded through a stack UTF8 buffer; no input-sized encoded sequence is retained.
            let mut utf8 = [0; 4];
            let encoded = encode_ccsid_text(
                u32::from(unicode.ccsid),
                ch.encode_utf8(&mut utf8),
                LineEnding::Lf,
            )
            .map_err(|_| ScreenError::Encoding)?;
            if encoded.substituted != 0 {
                return Err(ScreenError::Encoding);
            }
        }
        (None, CharacterForm::Sbcs) => {
            if matches!(field.dbcs, DbcsType::Only | DbcsType::Pure) {
                return Err(ScreenError::DbcsRequired);
            }
            let codec = if is_pure_dbcs_ccsid(session_ccsid) {
                pure_dbcs_codec_for_ccsid(session_ccsid)
            } else {
                codec_for_ccsid(session_ccsid)
            }
            .map_err(|_| ScreenError::Encoding)?;
            let mut units = [0; 2];
            let encoded = codec.encode(ch.encode_utf16(&mut units));
            if encoded.substituted != 0 || encoded.bytes.len() != 1 {
                return Err(ScreenError::Encoding);
            }
        }
        (None, CharacterForm::Dbcs) => {
            if field.dbcs == DbcsType::None {
                return Err(ScreenError::Encoding);
            }
            let codec = if is_pure_dbcs_ccsid(session_ccsid) {
                pure_dbcs_codec_for_ccsid(session_ccsid)
            } else {
                codec_for_ccsid(session_ccsid)
            }
            .map_err(|_| ScreenError::Encoding)?;
            if codec.encode_dbcs_char(u32::from(ch)).is_none() {
                return Err(ScreenError::Encoding);
            }
        }
        _ => return Err(ScreenError::Encoding),
    }
    Ok(())
}

/// Validate nonempty host bytes under call-local costs; signed-field callers exclude their reserved tail.
pub fn self_check_host(
    bytes: &[u8],
    kind: SelfCheck,
    limits: &ScreenLimits,
) -> Result<bool, ScreenError> {
    limits.check(R::RawBytes, bytes.len())?;
    let mut budget = Budget::new(*limits);
    self_check_with(bytes.iter().copied(), kind, &mut budget)
}
/// Host iterators avoid allocating a second field buffer; the input caller supplies its existing cumulative Work budget.
pub(crate) fn self_check_with(
    mut bytes: impl DoubleEndedIterator<Item = u8> + ExactSizeIterator,
    kind: SelfCheck,
    budget: &mut Budget,
) -> Result<bool, ScreenError> {
    budget.charge(R::Work, bytes.len())?;
    if bytes.len() == 0 {
        return Err(ScreenError::InvalidChecksumInput);
    }
    if bytes.len() == 1 {
        return Ok(true);
    }
    let check = bytes.next_back().ok_or(ScreenError::InvalidChecksumInput)? & 15;
    let check = if check > 9 { 0 } else { check };
    let modulus = match kind {
        SelfCheck::Mod10 => 10,
        SelfCheck::Mod11 => 11,
    };
    let mut sum = 0u8;
    let mut weight = 2u8;
    let mut all_zero = true;
    for byte in bytes.rev() {
        let digit = byte & 15;
        let digit = if digit > 9 { 0 } else { digit };
        all_zero &= digit == 0;
        let mut term = digit * weight;
        if kind == SelfCheck::Mod10 && term > 9 {
            term -= 9;
        }
        sum = (sum + term) % modulus;
        weight = match kind {
            SelfCheck::Mod10 => 3 - weight,
            SelfCheck::Mod11 => {
                if weight == 7 {
                    2
                } else {
                    weight + 1
                }
            }
        };
    }
    all_zero &= check == 0;
    Ok(all_zero || (modulus - sum) % modulus == check)
}
