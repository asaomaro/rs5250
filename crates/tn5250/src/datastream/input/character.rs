//! ACS PS5250::processCharKeyStroke/inputChar/insertChar/convertSBCSCharToDBCS/putSBChar/putDBChar facts, F17/F20/F21/F28/F46–F49.
//! Preparation never writes the trial: source case/width are preserved, while plain replacement encoding is refused (D7/D22).
use super::{
    super::{error::DisplayError, frame::FrameField, limits::Ledger},
    tables,
};
use crate::screen::{error::ScreenResource as R, field::DbcsType, model::Columns};
use std::fmt;
/// Encoding class retains private protocol bytes without a public raw-value adapter.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Encoding {
    Sbcs(u8),
    Dbcs([u8; 2]),
    Unicode([u8; 2]),
}
impl fmt::Debug for Encoding {
    /// Classification is sufficient for diagnostics; neither encoded input nor fallback bytes are printed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Sbcs(_) => "Sbcs",
            Self::Dbcs(_) => "Dbcs",
            Self::Unicode(_) => "Unicode",
        })
    }
}
/// One native scalar occupies at most Two; a received WireUnit pair remains Four in the separate span owner.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Prepared {
    pub(super) input: char,
    pub(super) display: char,
    pub(super) columns: Columns,
    pub(super) encoding: Encoding,
}
impl fmt::Debug for Prepared {
    /// Input characters remain secret even when a preparation is rejected later by field gates.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Prepared")
            .field("columns", &self.columns)
            .field("encoding", &self.encoding)
            .finish()
    }
}
/// Classification is available before host encoding so field operator gates retain their source precedence.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Candidate {
    pub(super) input: char,
    pub(super) display: char,
    pub(super) columns: Columns,
    ccsid: u32,
    unicode: bool,
}
impl fmt::Debug for Candidate {
    /// Neither transformed input nor semantic display is diagnostic metadata.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Candidate")
            .field("columns", &self.columns)
            .field("unicode", &self.unicode)
            .finish()
    }
}
/// Width precedes micro/monocase; source accented/default codepage conversion is identity for the five supported pages.
pub(super) fn classify(
    mut ch: char,
    field: &FrameField,
    ccsid: u32,
    ledger: &mut Ledger,
) -> Result<Candidate, DisplayError> {
    // Two UTF16 width lookups, sparse uppercase and scalar conversion fit this conservative fixed64-visit bound.
    ledger.screen.charge(R::Work, 64)?;
    if !super::super::text_tables::supports(ccsid) {
        return Err(DisplayError::Encoding);
    }
    if ch == ' '
        && crate::terminal_type::is_dbcs_ccsid(ccsid)
        && (matches!(field.spec.dbcs, DbcsType::Only | DbcsType::Pure)
            || (field.spec.dbcs == DbcsType::Either && field.either_active))
    {
        ch = '\u{3000}';
    }
    let mut units = [0; 2];
    let encoded = ch.encode_utf16(&mut units);
    let unicode = field.spec.unicode.is_some();
    let wide = if unicode {
        super::super::unicode_width::count(encoded[0]) == 2
    } else {
        let mut wide = false;
        for &unit in encoded.iter() {
            wide |= tables::legacy_wide(ccsid, unit)?;
        }
        wide
    };
    if matches!(ccsid, 37 | 273) && ch == '\u{3bc}' {
        ch = '\u{b5}';
    }
    if field.spec.ffw.monocase() && !wide && ch != '\u{b5}' && ch.len_utf16() == 1 {
        ch = char::from_u32(u32::from(tables::upper(ch as u16))).ok_or(DisplayError::Encoding)?;
    }
    let columns = if wide { Columns::Two } else { Columns::One };
    let display = match ch {
        '\u{e}' | '\u{f}' => ' ',
        '\u{1c}' => '*',
        '\u{1e}' => ';',
        _ => ch,
    };
    Ok(Candidate {
        input: ch,
        display,
        columns,
        ccsid,
        unicode,
    })
}
/// Encode only after the caller's character/field checks, so an ordinary-wide operator97 is not replaced by Encoding.
pub(super) fn encode(value: Candidate, ledger: &mut Ledger) -> Result<Prepared, DisplayError> {
    // Fallback ranges and genuine codec maps have bounded searches; no input-sized walk or buffer is involved.
    ledger.screen.charge(R::Work, 64)?;
    let Candidate {
        input: ch,
        display,
        columns,
        ccsid,
        unicode,
    } = value;
    let encoding = if unicode {
        let host = if ch.len_utf16() == 2 {
            tables::supplementary_fallback(ccsid, ch)?
        } else if columns == Columns::Two {
            tables::wide_fallback(ccsid, ch as u16)?
        } else {
            [tables::narrow_fallback(ccsid, ch as u16)?, 0]
        };
        Encoding::Unicode(host)
    } else {
        let codec = ts5250_ebcdic::codec_for_ccsid(ccsid).map_err(|_| DisplayError::Encoding)?;
        if columns == Columns::Two {
            let pair = codec
                .encode_dbcs_char(u32::from(ch))
                .ok_or(DisplayError::Encoding)?
                .to_be_bytes();
            if codec.decode_dbcs_pair(pair[0], pair[1]) != Some(u32::from(ch)) {
                return Err(DisplayError::Encoding);
            }
            Encoding::Dbcs(pair)
        } else {
            // Existing codec returns a Vec; mixed encoding may reserve its initial8byte growth even though a valid narrow result is one byte.
            ledger.reserve(8)?;
            let mut units = [0; 2];
            let value = codec.encode(ch.encode_utf16(&mut units));
            // Best-fit aliases can report zero substitutions while losing the original scalar (native-display-input D28).
            if value.substituted != 0
                || value.bytes.len() != 1
                || codec.decode_byte(value.bytes[0]) != u32::from(ch)
            {
                return Err(DisplayError::Encoding);
            }
            Encoding::Sbcs(value.bytes[0])
        }
    };
    Ok(Prepared {
        input: ch,
        display,
        columns,
        encoding,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, DisplayState, frame::FrameField, limits::DisplayLimits},
        screen::{
            attributes::DisplayAttribute,
            field::{ContinuedSegment, Ffw, FieldSpec, Progression, UnicodeField},
        },
        terminal_type::ScreenSize,
    };
    /// Tests compose the two production steps; the editor can insert field/operator checks between them.
    fn checked_prepare(
        ch: char,
        field: &FrameField,
        ccsid: u32,
        ledger: &mut Ledger,
    ) -> Result<Prepared, DisplayError> {
        let value = classify(ch, field, ccsid, ledger)?;
        encode(value, ledger)
    }
    /// Caller-owned metadata contains no character cache and no encoded input values.
    fn field(unicode: bool, ffw: u16) -> FrameField {
        FrameField {
            order: 0,
            spec: FieldSpec {
                start: 2,
                len: 8,
                input_len: 8,
                ffw: Ffw::new(ffw),
                attribute: DisplayAttribute::default(),
                dbcs: DbcsType::None,
                continued: ContinuedSegment::None,
                progress: Progression::None,
                unicode: unicode.then_some(UnicodeField { ccsid: 1200 }),
                max_return_bytes: None,
                self_check: None,
            },
            either_active: false,
            exit_ready: false,
            word_wrap: false,
            pointer_aid: None,
            highlight: None,
        }
    }
    /// Preparation is allocation-free for Unicode and wide plain, while narrow plain reserves codec temporary ownership.
    fn prepared(ch: char, field: &FrameField, ccsid: u32) -> Result<Prepared, DisplayError> {
        checked_prepare(
            ch,
            field,
            ccsid,
            &mut Ledger::new(DisplayLimits::default(), 0).unwrap(),
        )
    }
    /// All120 Unicode case/micro targets compare both transformed display and the independent input fallback bytes.
    #[test]
    fn unicode_monocase_and_micro_targets_match_numeric_input_facts() {
        let data: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/data/display-character-case.json"
        ))
        .unwrap();
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 240);
        let mut by_source = [0, 0];
        for row in rows.iter().filter(|row| row["mode"] == 5) {
            assert!(row["exception"].is_null());
            assert!(row["input_sends"].as_array().unwrap().is_empty());
            let ch = char::from_u32(row["scalar"].as_u64().unwrap() as u32).unwrap();
            let value = prepared(
                ch,
                &field(true, row["ffw"].as_u64().unwrap() as u16),
                row["ccsid"].as_u64().unwrap() as u32,
            )
            .unwrap();
            let columns = row["after"]["cursor"].as_u64().unwrap() as usize - 2;
            assert_eq!(value.columns.count(), columns);
            let expected = if row["after"]["TextPlane"][2].as_u64().unwrap() >= 0xd800
                && row["after"]["TextPlane"][2].as_u64().unwrap() <= 0xdbff
            {
                char::from_u32(
                    0x10000
                        + ((row["after"]["TextPlane"][2].as_u64().unwrap() as u32 - 0xd800) << 10)
                        + (row["after"]["TextPlane"][3].as_u64().unwrap() as u32 - 0xdc00),
                )
                .unwrap()
            } else {
                char::from_u32(row["after"]["TextPlane"][2].as_u64().unwrap() as u32).unwrap()
            };
            assert_eq!(value.display, expected);
            let Encoding::Unicode(host) = value.encoding else {
                panic!("Unicode preparation required")
            };
            for (index, byte) in host[..columns].iter().enumerate() {
                assert_eq!(
                    u64::from(*byte),
                    row["after"]["HostPlane"][index + 2].as_u64().unwrap()
                );
            }
            by_source[usize::from(row["source"] == "acs-micro-input-observations.json")] += 1;
        }
        assert_eq!(by_source, [80, 40]);
    }
    /// The editor can decide an ordinary-wide operator rejection before any fallback lookup or codec allocation.
    #[test]
    fn classification_is_available_before_encoding_and_keeps_candidate_secret() {
        let limits = DisplayLimits {
            max_working_bytes: 0,
            ..Default::default()
        };
        let mut ledger = Ledger::new(limits, 0).unwrap();
        let value = classify('μ', &field(false, 0x4000), 930, &mut ledger).unwrap();
        assert_eq!(value.columns, Columns::Two);
        assert_eq!(value.input, 'μ');
        assert!(!format!("{value:?}").contains('μ'));
        assert_eq!(ledger.screen.used(R::Work), 64);
    }
    /// Plain input cannot use lossy host fallback; the complete scalar must have a genuine encoding in the selected physical form.
    #[test]
    fn plain_codec_is_genuine_and_full_scalar_while_unicode_fallback_preserves_semantics() {
        let f = field(false, 0x4000);
        assert_eq!(
            prepared('a', &f, 930).unwrap().encoding,
            Encoding::Sbcs(0x62)
        );
        for ccsid in [37, 273] {
            for ch in ['Ａ', '３'] {
                let codec = ts5250_ebcdic::codec_for_ccsid(ccsid).unwrap();
                let mut units = [0; 2];
                let aliased = codec.encode(ch.encode_utf16(&mut units));
                assert_eq!(aliased.substituted, 0);
                assert_eq!(aliased.bytes.len(), 1);
                assert_ne!(codec.decode_byte(aliased.bytes[0]), u32::from(ch));
                assert_eq!(prepared(ch, &f, ccsid).unwrap_err(), DisplayError::Encoding);
            }
            assert_eq!(
                prepared('一', &f, ccsid).unwrap_err(),
                DisplayError::Encoding
            );
            assert_eq!(
                prepared('𠀋', &f, ccsid).unwrap_err(),
                DisplayError::Encoding
            );
            let unicode = prepared('𠀋', &field(true, 0x4000), ccsid).unwrap();
            assert_eq!(unicode.columns, Columns::Two);
            assert_eq!(unicode.encoding, Encoding::Unicode([0x6f, 0]));
            assert_eq!(unicode.display, '𠀋');
        }
        let plain = prepared('𠀋', &f, 1399).unwrap();
        assert_eq!(plain.columns, Columns::Two);
        assert_eq!(plain.encoding, Encoding::Dbcs([0xb3, 0x42]));
        assert_eq!(plain.display, '𠀋');
        for (ccsid, ch) in [(930, '—'), (939, '—'), (1399, '栅')] {
            let codec = ts5250_ebcdic::codec_for_ccsid(ccsid).unwrap();
            let pair = codec.encode_dbcs_char(u32::from(ch)).unwrap().to_be_bytes();
            let canonical = codec.decode_dbcs_pair(pair[0], pair[1]).unwrap();
            assert_ne!(canonical, u32::from(ch));
            assert_eq!(prepared(ch, &f, ccsid).unwrap_err(), DisplayError::Encoding);
            assert_eq!(
                prepared(char::from_u32(canonical).unwrap(), &f, ccsid)
                    .unwrap()
                    .encoding,
                Encoding::Dbcs(pair)
            );
        }
        for ccsid in [930, 939] {
            assert_eq!(
                prepared('😀', &f, ccsid).unwrap_err(),
                DisplayError::Encoding
            );
            assert_eq!(
                prepared('𠀋', &field(true, 0x4000), ccsid)
                    .unwrap()
                    .encoding,
                Encoding::Unicode([0xfe, 0xfe])
            );
        }
        assert_eq!(
            prepared('\u{10000e}', &field(true, 0x4000), 1399).unwrap_err(),
            DisplayError::Encoding
        );
    }
    /// DBCS field-space conversion happens before width/case; inactive Either and nonDBCS pages keep ASCII space.
    #[test]
    fn field_space_uses_actual_either_state_and_semantic_controls_are_separate() {
        for ccsid in [37, 273, 930, 939, 1399] {
            for kind in [
                DbcsType::None,
                DbcsType::Only,
                DbcsType::Pure,
                DbcsType::Either,
                DbcsType::Open,
            ] {
                for active in [false, true] {
                    let mut f = field(true, 0x4020);
                    f.spec.dbcs = kind;
                    f.either_active = active;
                    let value = prepared(' ', &f, ccsid).unwrap();
                    let converted = matches!(ccsid, 930 | 939 | 1399)
                        && (matches!(kind, DbcsType::Only | DbcsType::Pure)
                            || (kind == DbcsType::Either && active));
                    assert_eq!(value.input, if converted { '\u{3000}' } else { ' ' });
                    assert_eq!(
                        value.columns,
                        if converted {
                            Columns::Two
                        } else {
                            Columns::One
                        }
                    );
                }
            }
        }
        for ccsid in [37, 273, 930, 939, 1399] {
            for (input, display, host) in [
                ('\0', '\0', 0),
                ('\u{e}', ' ', 14),
                ('\u{f}', ' ', 15),
                ('\u{1c}', '*', 28),
                ('\u{1e}', ';', 30),
            ] {
                let value = prepared(input, &field(true, 0x4000), ccsid).unwrap();
                assert_eq!(
                    (value.input, value.display, value.encoding),
                    (input, display, Encoding::Unicode([host, 0]))
                );
            }
        }
    }
    /// Zero/exact Work and codec Working are checked before allocation; preparations do not mutate any frame or disclose input in Debug.
    #[test]
    fn preparation_limits_privacy_and_nonmutation_are_explicit() {
        let f = field(true, 0x4000);
        for work in [0, 127, 128] {
            let limits = DisplayLimits {
                screen: crate::screen::limits::ScreenLimits {
                    max_work: work,
                    ..Default::default()
                },
                max_working_bytes: 0,
                ..Default::default()
            };
            let result = checked_prepare('𠀋', &f, 1399, &mut Ledger::new(limits, 0).unwrap());
            assert_eq!(result.is_ok(), work == 128);
        }
        for capacity in [7, 8] {
            let limits = DisplayLimits {
                max_working_bytes: capacity,
                ..Default::default()
            };
            assert_eq!(
                checked_prepare(
                    'a',
                    &field(false, 0x4000),
                    37,
                    &mut Ledger::new(limits, 0).unwrap()
                )
                .is_ok(),
                capacity == 8
            );
        }
        let s = DisplayState::new(
            DisplayConfig {
                ccsid: 1399,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let before = s.frame.cells.clone();
        let value = prepared('𠀋', &f, 1399).unwrap();
        assert!(!format!("{value:?}").contains('𠀋'));
        assert!(!format!("{value:?}").contains("179"));
        assert!(s.frame.cells.iter().zip(before.iter()).all(|(a, b)| a == b));
        assert_eq!(prepared('a', &f, 999).unwrap_err(), DisplayError::Encoding);
    }
}
