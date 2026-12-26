//! Numeric facts: ACS CodePage::IsDBCSChar/uni2sb/uni2db and Java21.0.13.0.3 Character.toUpperCase(char).
//! Sources: native-display-input F21/F28/F47–F49; every table is indexed by a bounded unit/scalar, not original code.
//! Sparse uppercase is one-unit mapping; full String uppercase would expand values and corrupt physical fit.
use super::super::error::DisplayError;
/// Legacy non-Unicode occupation differs from canonical Unicode width; 1399 additionally includes U00A6.
const LEGACY_WIDE: &[(u16, u16)] = &[
    (128, 161),
    (164, 164),
    (167, 171),
    (173, 174),
    (176, 1279),
    (1536, 1791),
    (3840, 4095),
    (4352, 4607),
    (6144, 6399),
    (7680, 8253),
    (8255, 8360),
    (8362, 9607),
    (9609, 10175),
    (10496, 10751),
    (11904, 12019),
    (12272, 12283),
    (12288, 40869),
    (40960, 42239),
    (44032, 55203),
    (55296, 63599),
    (63744, 65023),
    (65056, 65376),
    (65504, 65510),
    (65520, 65535),
];
/// Bounded binary search over measured inclusive legacy ranges; no Unicode library width guess is involved.
pub(super) fn legacy_wide(ccsid: u32, unit: u16) -> Result<bool, DisplayError> {
    match ccsid {
        37 | 273 => return Ok(false),
        930 | 5026 | 939 | 931 | 5035 | 1399 => {}
        _ => return Err(DisplayError::Encoding),
    }
    if ccsid == 1399 && unit == 166 {
        return Ok(true);
    }
    Ok(LEGACY_WIDE
        .binary_search_by(|&(start, end)| {
            if unit < start {
                std::cmp::Ordering::Greater
            } else if unit > end {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok())
}
/// Numeric sparse mapping has1190 sorted BE16 input/output pairs; unknown units are identity.
pub(super) fn upper(unit: u16) -> u16 {
    let data = include_bytes!("unit-upper.bin");
    let mut low = 0;
    let mut high = data.len() / 4;
    while low < high {
        let mid = low + (high - low) / 2;
        let at = mid * 4;
        let key = u16::from_be_bytes([data[at], data[at + 1]]);
        match unit.cmp(&key) {
            std::cmp::Ordering::Less => high = mid,
            std::cmp::Ordering::Greater => low = mid + 1,
            std::cmp::Ordering::Equal => return u16::from_be_bytes([data[at + 2], data[at + 3]]),
        }
    }
    unit
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Both measured overloads agreed; all65536 units perpage/mode check the runtime owner rather than a copied Unicode width table.
    #[test]
    fn all_measured_unit_widths_match_legacy_and_shared_canonical_owners() {
        let data: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-character-width.json"
        ))
        .unwrap();
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 10);
        for row in rows {
            let ccsid = row["ccsid"].as_u64().unwrap() as u32;
            let unicode = row["unicode"].as_bool().unwrap();
            let ranges = row["inclusive_runs"].as_array().unwrap();
            let mut count = 0;
            for unit in 0..=u16::MAX {
                let expected = ranges.iter().any(|r| {
                    u64::from(unit) >= r[0].as_u64().unwrap()
                        && u64::from(unit) <= r[1].as_u64().unwrap()
                });
                let actual = if unicode {
                    super::super::super::unicode_width::count(unit) == 2
                } else {
                    legacy_wide(ccsid, unit).unwrap()
                };
                assert_eq!(
                    actual, expected,
                    "page {ccsid} unicode {unicode} unit {unit}"
                );
                count += usize::from(actual);
            }
            assert_eq!(count, row["wide_units"].as_u64().unwrap() as usize);
        }
    }
    /// Every unit checks the sparse lookup, not just the1190 changed values; sharp-s and surrogate identity stay intact.
    #[test]
    fn all_upper_units_match_exact_sparse1190facts() {
        let data: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-character-upper.json"
        ))
        .unwrap();
        let pairs = data["pairs"].as_array().unwrap();
        assert_eq!(pairs.len(), 1190);
        let mut next = 0;
        let mut changed = 0;
        for unit in 0..=u16::MAX {
            let expected =
                if next < pairs.len() && pairs[next][0].as_u64().unwrap() == u64::from(unit) {
                    let value = pairs[next][1].as_u64().unwrap() as u16;
                    next += 1;
                    value
                } else {
                    unit
                };
            assert_eq!(upper(unit), expected);
            changed += usize::from(expected != unit);
        }
        assert_eq!(changed, 1190);
        assert_eq!(next, 1190);
        assert_eq!(upper(0xdf), 0xdf);
        assert_eq!(upper(0xd840), 0xd840);
    }
}
/// Unicode input's narrow fallback is uni2sb, distinct from WDSF's two-byte fallback; exception sentinels become fixed errors (F47).
pub(super) fn narrow_fallback(ccsid: u32, unit: u16) -> Result<u8, DisplayError> {
    let data: &[u8] = match ccsid {
        37 => include_bytes!("sbcs-fallback-37.bin"),
        273 => include_bytes!("sbcs-fallback-273.bin"),
        930 | 5026 => include_bytes!("sbcs-fallback-930.bin"),
        939 | 931 | 5035 => include_bytes!("sbcs-fallback-939.bin"),
        1399 => include_bytes!("sbcs-fallback-1399.bin"),
        _ => return Err(DisplayError::Encoding),
    };
    let mut low = 0;
    let mut high = data.len() / 6;
    while low < high {
        let mid = low + (high - low) / 2;
        let at = mid * 6;
        let start = u16::from_be_bytes([data[at], data[at + 1]]);
        let end = u16::from_be_bytes([data[at + 2], data[at + 3]]);
        if unit < start {
            high = mid;
        } else if unit > end {
            low = mid + 1;
        } else {
            return u8::try_from(i16::from_be_bytes([data[at + 4], data[at + 5]]))
                .map_err(|_| DisplayError::Encoding);
        }
    }
    Err(DisplayError::Encoding)
}
#[cfg(test)]
mod fallback_tests {
    use super::*;
    /// All327680 lookups include the measured isolated-surrogate exception domain without allowing a panic or invented value.
    #[test]
    fn all_unicode_narrow_fallback_units_match_five_source_tables() {
        let data: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-input-sbcs-fallback.json"
        ))
        .unwrap();
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 5);
        for row in rows {
            let ccsid = row["ccsid"].as_u64().unwrap() as u32;
            let ranges = row["ranges"].as_array().unwrap();
            let mut at = 0;
            let mut failures = 0;
            for unit in 0..=u16::MAX {
                while u64::from(unit) > ranges[at][1].as_u64().unwrap() {
                    at += 1;
                }
                assert!(u64::from(unit) >= ranges[at][0].as_u64().unwrap());
                let value = ranges[at][2].as_i64().unwrap();
                let actual = narrow_fallback(ccsid, unit);
                if value < 0 {
                    assert_eq!(actual.unwrap_err(), DisplayError::Encoding);
                    failures += 1;
                } else {
                    assert_eq!(actual.unwrap(), value as u8);
                }
            }
            assert_eq!(
                failures,
                if matches!(ccsid, 37 | 273) {
                    2048
                } else {
                    1024
                }
            );
        }
    }
}
/// Input wide BMP fallback is ACS uni2db before WDSF's extra substitution rules; negative source results never become raw bytes (F48).
pub(super) fn wide_fallback(ccsid: u32, unit: u16) -> Result<[u8; 2], DisplayError> {
    let data: &[u8] = match ccsid {
        37 => include_bytes!("dbcs-fallback-37.bin"),
        273 => include_bytes!("dbcs-fallback-273.bin"),
        930 | 5026 => include_bytes!("dbcs-fallback-930.bin"),
        939 | 931 | 5035 => include_bytes!("dbcs-fallback-939.bin"),
        1399 => include_bytes!("dbcs-fallback-1399.bin"),
        _ => return Err(DisplayError::Encoding),
    };
    let mut low = 0;
    let mut high = data.len() / 8;
    while low < high {
        let mid = low + (high - low) / 2;
        let at = mid * 8;
        let start = u16::from_be_bytes([data[at], data[at + 1]]);
        let end = u16::from_be_bytes([data[at + 2], data[at + 3]]);
        if unit < start {
            high = mid;
        } else if unit > end {
            low = mid + 1;
        } else {
            return u16::try_from(i32::from_be_bytes(
                data[at + 4..at + 8]
                    .try_into()
                    .map_err(|_| DisplayError::Encoding)?,
            ))
            .map(u16::to_be_bytes)
            .map_err(|_| DisplayError::Encoding);
        }
    }
    Err(DisplayError::Encoding)
}
/// Supplementary input fallback uses the complete scalar, including the single measured source exception (F49/D22).
pub(super) fn supplementary_fallback(ccsid: u32, ch: char) -> Result<[u8; 2], DisplayError> {
    let cp = u32::from(ch);
    if cp < 0x10000 {
        return Err(DisplayError::Encoding);
    }
    let data: &[u8] = match ccsid {
        37 => include_bytes!("supplementary-fallback-37.bin"),
        273 => include_bytes!("supplementary-fallback-273.bin"),
        930 | 5026 => include_bytes!("supplementary-fallback-930.bin"),
        939 | 931 | 5035 => include_bytes!("supplementary-fallback-939.bin"),
        1399 => include_bytes!("supplementary-fallback-1399.bin"),
        _ => return Err(DisplayError::Encoding),
    };
    let mut low = 0;
    let mut high = data.len() / 12;
    while low < high {
        let mid = low + (high - low) / 2;
        let at = mid * 12;
        let start = u32::from_be_bytes(
            data[at..at + 4]
                .try_into()
                .map_err(|_| DisplayError::Encoding)?,
        );
        let end = u32::from_be_bytes(
            data[at + 4..at + 8]
                .try_into()
                .map_err(|_| DisplayError::Encoding)?,
        );
        if cp < start {
            high = mid;
        } else if cp > end {
            low = mid + 1;
        } else {
            return u16::try_from(i32::from_be_bytes(
                data[at + 8..at + 12]
                    .try_into()
                    .map_err(|_| DisplayError::Encoding)?,
            ))
            .map(u16::to_be_bytes)
            .map_err(|_| DisplayError::Encoding);
        }
    }
    Err(DisplayError::Encoding)
}
#[cfg(test)]
mod wide_fallback_tests {
    use super::*;
    /// Every BMP lookup checks captured input conversion, including control/surrogate source exceptions distinct from WDSF.
    #[test]
    fn all_bmp_input_wide_fallbacks_match_numeric_ranges() {
        let data: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-input-dbcs-fallback.json"
        ))
        .unwrap();
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 5);
        for row in rows {
            let ranges = row["ranges"].as_array().unwrap();
            let ccsid = row["ccsid"].as_u64().unwrap() as u32;
            let mut at = 0;
            for unit in 0..=u16::MAX {
                while u64::from(unit) > ranges[at][1].as_u64().unwrap() {
                    at += 1;
                }
                assert!(u64::from(unit) >= ranges[at][0].as_u64().unwrap());
                let expected = ranges[at][2].as_i64().unwrap();
                let actual = wide_fallback(ccsid, unit);
                if expected < 0 {
                    assert_eq!(actual.unwrap_err(), DisplayError::Encoding);
                } else {
                    assert_eq!(actual.unwrap(), (expected as u16).to_be_bytes());
                }
            }
        }
    }
    /// The full supplementary domain uses one immutable range owner; U10000E1399 remains a fixed failure.
    #[test]
    fn all_supplementary_input_fallbacks_match_numeric_ranges() {
        let data: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-input-supplementary-fallback.json"
        ))
        .unwrap();
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 5);
        let mut checked = 0;
        let mut failures = 0;
        for row in rows {
            let ranges = row["ranges"].as_array().unwrap();
            let ccsid = row["ccsid"].as_u64().unwrap() as u32;
            let mut at = 0;
            for cp in 0x10000..=0x10ffff {
                while u64::from(cp) > ranges[at][1].as_u64().unwrap() {
                    at += 1;
                }
                assert!(u64::from(cp) >= ranges[at][0].as_u64().unwrap());
                let expected = ranges[at][2].as_i64().unwrap();
                let actual = supplementary_fallback(ccsid, char::from_u32(cp).unwrap());
                if expected < 0 {
                    assert_eq!(actual.unwrap_err(), DisplayError::Encoding);
                    failures += 1;
                } else {
                    assert_eq!(actual.unwrap(), (expected as u16).to_be_bytes());
                }
                checked += 1;
            }
        }
        assert_eq!(checked, 5 * 1048576);
        assert_eq!(failures, 1);
    }
}
