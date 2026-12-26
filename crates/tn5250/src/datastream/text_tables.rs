//! Functional numeric observations of ACS CodePage::uni2db/db2uni; work F37–F41.
//! No vendor expressions are embedded: bounded lookups use independently captured numeric facts.
use super::error::DisplayError;
/// Only canonical code pages measured through both native ACS routes are a current display contract.
pub(super) fn supports(ccsid: u32) -> bool {
    matches!(ccsid, 37 | 273 | 930 | 931 | 939 | 1399 | 5026 | 5035)
}
/// Dense BE16 fallback preserves all special wire units without per-character encoding allocations.
pub(super) fn fallback(ccsid: u32, unit: u16) -> Result<[u8; 2], DisplayError> {
    let table: &[u8] = match ccsid {
        37 => include_bytes!("data/unicode-fallback-37.bin"),
        273 => include_bytes!("data/unicode-fallback-273.bin"),
        930 | 5026 => include_bytes!("data/unicode-fallback-930.bin"),
        939 | 931 | 5035 => include_bytes!("data/unicode-fallback-939.bin"),
        1399 => include_bytes!("data/unicode-fallback-1399.bin"),
        _ => return Err(DisplayError::Encoding),
    };
    let at = usize::from(unit) * 2;
    Ok([table[at], table[at + 1]])
}
/// Interval tables retain supplementary scalar results and turn the two observed vendor exceptions into fixed failures.
pub(super) fn dbcs(ccsid: u32, pair: u16) -> Result<char, DisplayError> {
    let table: &[u8] = match ccsid {
        37 => include_bytes!("data/dbcs-display-37.bin"),
        273 => include_bytes!("data/dbcs-display-273.bin"),
        930 | 5026 => include_bytes!("data/dbcs-display-930.bin"),
        939 | 931 | 5035 => include_bytes!("data/dbcs-display-939.bin"),
        1399 => include_bytes!("data/dbcs-display-1399.bin"),
        _ => return Err(DisplayError::Encoding),
    };
    let mut low = 0;
    let mut high = table.len() / 8;
    while low < high {
        let mid = low + (high - low) / 2;
        let entry = &table[mid * 8..mid * 8 + 8];
        let start = u16::from_le_bytes([entry[0], entry[1]]);
        let end = u16::from_le_bytes([entry[2], entry[3]]);
        if pair < start {
            high = mid;
        } else if pair > end {
            low = mid + 1;
        } else {
            let scalar = i32::from_le_bytes(
                entry[4..8]
                    .try_into()
                    .map_err(|_| DisplayError::InvalidFrame)?,
            );
            return u32::try_from(scalar)
                .ok()
                .and_then(char::from_u32)
                .ok_or(DisplayError::Encoding);
        }
    }
    Err(DisplayError::Encoding)
}
