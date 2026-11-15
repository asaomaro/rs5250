use serde_json::Value;
use ts5250_tn5250::screen::{
    attributes::DisplayAttribute,
    character_class::{is_alpha, is_digits, is_numeric},
    error::{ScreenError, ScreenResource as R},
    field::{ContinuedSegment, DbcsType, Ffw, FieldSpec, Progression, SelfCheck, UnicodeField},
    limits::ScreenLimits,
    model::Columns,
    validation::{CharacterForm as F, SignPolicy, check_character_rules, self_check_host},
};

/// Only numeric source facts enter normal tests; no vendor code or generator is executed.
fn facts() -> Value {
    serde_json::from_str(include_str!("data/screen-validation.json")).unwrap()
}
/// Fields are explicit metadata, with no implicit trimming or current-content exemption.
fn field(ffw: u16) -> FieldSpec {
    FieldSpec {
        start: 9,
        len: 8,
        input_len: 8,
        ffw: Ffw::new(ffw),
        attribute: DisplayAttribute::default(),
        dbcs: DbcsType::None,
        continued: ContinuedSegment::None,
        progress: Progression::None,
        unicode: None,
        max_return_bytes: None,
        self_check: None,
    }
}

/// All representable Java-char values compare against independent recorded ranges and exact ACS counts.
#[test]
fn every_bmp_scalar_matches_observed_classification() {
    let data = facts();
    for (key, count, test) in [
        ("alpha_ranges", 2812, is_alpha as fn(char) -> bool),
        ("numeric_ranges", 375, is_numeric as fn(char) -> bool),
        ("digits_ranges", 371, is_digits as fn(char) -> bool),
    ] {
        let ranges = data[key].as_array().unwrap();
        let mut accepted = 0;
        let mut valid_scalars = 0;
        for cp in 0..=u16::MAX {
            let Some(ch) = char::from_u32(u32::from(cp)) else {
                continue;
            };
            valid_scalars += 1;
            let expected = ranges.iter().any(|r| {
                u64::from(cp) >= r[0].as_u64().unwrap() && u64::from(cp) <= r[1].as_u64().unwrap()
            });
            assert_eq!(test(ch), expected, "{key} {cp:x}");
            accepted += usize::from(test(ch));
        }
        assert_eq!(valid_scalars, 63488);
        assert_eq!(accepted, count);
        for ch in ['𠀋', '😀', '\u{10ffff}'] {
            assert!(!test(ch));
        }
    }
    assert!(is_alpha(' '));
    assert!(is_numeric('+'));
    assert!(!is_alpha('+'));
    assert!(is_digits('\0'));
    assert!(!is_digits(' '));
}

/// Unicode encoding isolates ACS signed rules from an unrelated session code page's representability.
#[test]
fn saved_signed_and_keyboard_gates_match_static_rules() {
    let data = facts();
    let mut checked = 0;
    let mut invalid_scalars = 0;
    for row in data["input"]["signed"].as_array().unwrap() {
        let cp = row[2].as_u64().unwrap() as u32;
        let Some(ch) = char::from_u32(cp) else {
            invalid_scalars += 1;
            continue;
        };
        let mut f = field(0x700);
        f.unicode = Some(UnicodeField { ccsid: 1208 });
        f.max_return_bytes = None;
        let policy = if row[0].as_bool().unwrap() {
            SignPolicy::Allow
        } else {
            SignPolicy::Reserved
        };
        let slot = row[1].as_u64().unwrap() as usize - 9;
        assert_eq!(
            check_character_rules(
                &f,
                slot,
                ch,
                F::Unicode {
                    columns: Columns::One
                },
                37,
                policy
            )
            .is_ok(),
            row[3].as_i64().unwrap() == 0
        );
        checked += 1;
    }
    assert_eq!(checked, 66);
    assert_eq!(invalid_scalars, 6);
    for row in data["input"]["keyboard_gates"].as_array().unwrap() {
        let f = field(row[0].as_u64().unwrap() as u16);
        let result = check_character_rules(&f, 0, 'A', F::Sbcs, 37, SignPolicy::Reserved);
        match f.ffw.raw() {
            0 => assert_eq!(result, Ok(())),
            0x2000 => assert_eq!(result, Err(ScreenError::Protected)),
            0x600 => assert_eq!(result, Err(ScreenError::KeyboardInput)),
            _ => panic!("unknown gate"),
        }
    }
}

/// Character class and actual encoding remain independent gates; hidden/current values never bypass either.
#[test]
fn classes_encoding_and_no_implicit_transform_are_distinct() {
    for (ffw, ch, ok) in [
        (0x100, 'A', true),
        (0x100, '+', false),
        (0x300, '+', true),
        (0x300, 'A', false),
        (0x500, '5', true),
        (0x500, ' ', false),
        (0x700, ' ', false),
    ] {
        assert_eq!(
            check_character_rules(&field(ffw), 0, ch, F::Sbcs, 37, SignPolicy::Reserved).is_ok(),
            ok
        );
    }
    assert_eq!(
        check_character_rules(&field(0x500), 0, '١', F::Sbcs, 37, SignPolicy::Reserved),
        Err(ScreenError::Encoding)
    );
    let mut f = field(0x500);
    f.attribute = DisplayAttribute::new(0x27).unwrap();
    assert_eq!(
        check_character_rules(&f, 0, 'A', F::Sbcs, 37, SignPolicy::Reserved),
        Err(ScreenError::CharacterClass)
    );
    // Dotless i is not encodable in CCSID 37; silently uppercasing to ASCII I would falsely accept it.
    assert_eq!(
        check_character_rules(&field(0x20), 0, 'ı', F::Sbcs, 37, SignPolicy::Reserved),
        Err(ScreenError::Encoding)
    );
    assert_eq!(
        check_character_rules(&field(0), 0, '𠀋', F::Sbcs, 37, SignPolicy::Reserved),
        Err(ScreenError::Encoding)
    );
    assert_eq!(
        check_character_rules(&field(0), 0, 'A', F::Sbcs, u32::MAX, SignPolicy::Reserved),
        Err(ScreenError::Encoding)
    );
}

/// Every field-mode/form combination observes encoding identity and independently declared physical width.
#[test]
fn dbcs_unicode_forms_and_physical_boundaries_are_checked() {
    for dbcs in [
        DbcsType::None,
        DbcsType::Only,
        DbcsType::Pure,
        DbcsType::Either,
        DbcsType::Open,
    ] {
        let mut f = field(0);
        f.dbcs = dbcs;
        let only = matches!(dbcs, DbcsType::Only | DbcsType::Pure);
        assert_eq!(
            check_character_rules(&f, 0, 'A', F::Sbcs, 939, SignPolicy::Reserved).is_ok(),
            !only
        );
        assert_eq!(
            check_character_rules(&f, 0, '漢', F::Dbcs, 939, SignPolicy::Reserved).is_ok(),
            dbcs != DbcsType::None
        );
        assert_eq!(
            check_character_rules(
                &f,
                0,
                'A',
                F::Unicode {
                    columns: Columns::One
                },
                939,
                SignPolicy::Reserved
            ),
            Err(ScreenError::Encoding)
        );
        f.unicode = Some(UnicodeField { ccsid: 1200 });
        f.max_return_bytes = Some(1);
        assert_eq!(
            check_character_rules(
                &f,
                0,
                '𠀋',
                F::Unicode {
                    columns: Columns::One
                },
                u32::MAX,
                SignPolicy::Reserved
            )
            .is_ok(),
            !only
        );
        assert_eq!(
            check_character_rules(
                &f,
                0,
                '𠀋',
                F::Unicode {
                    columns: Columns::Two
                },
                u32::MAX,
                SignPolicy::Reserved
            ),
            Ok(())
        );
        assert_eq!(
            check_character_rules(&f, 0, 'A', F::Sbcs, 939, SignPolicy::Reserved),
            Err(ScreenError::Encoding)
        );
        assert_eq!(
            check_character_rules(&f, 0, '漢', F::Dbcs, 939, SignPolicy::Reserved),
            Err(ScreenError::Encoding)
        );
        assert_eq!(
            check_character_rules(
                &f,
                7,
                '漢',
                F::Unicode {
                    columns: Columns::Two
                },
                939,
                SignPolicy::Reserved
            ),
            Err(ScreenError::InvalidPosition)
        );
    }
    let mut f = field(0);
    f.dbcs = DbcsType::Pure;
    for ccsid in [300, 16684] {
        assert_eq!(
            check_character_rules(&f, 0, '漢', F::Dbcs, ccsid, SignPolicy::Reserved),
            Ok(())
        );
    }
    f.dbcs = DbcsType::Either;
    assert_eq!(
        check_character_rules(&f, 7, '漢', F::Dbcs, 939, SignPolicy::Reserved),
        Err(ScreenError::InvalidPosition)
    );
    assert_eq!(
        check_character_rules(&f, 8, 'A', F::Sbcs, 939, SignPolicy::Reserved),
        Err(ScreenError::InvalidPosition)
    );
    assert_eq!(
        check_character_rules(&f, usize::MAX, 'A', F::Sbcs, 939, SignPolicy::Reserved),
        Err(ScreenError::InvalidPosition)
    );
    assert_eq!(
        check_character_rules(&f, 0, '😀', F::Dbcs, 939, SignPolicy::Reserved),
        Err(ScreenError::Encoding)
    );
    f.unicode = Some(UnicodeField { ccsid: 819 });
    f.max_return_bytes = None;
    assert_eq!(
        check_character_rules(
            &f,
            0,
            '漢',
            F::Unicode {
                columns: Columns::One
            },
            939,
            SignPolicy::Reserved
        ),
        Err(ScreenError::Encoding)
    );
    f.unicode = Some(UnicodeField { ccsid: u16::MAX });
    f.max_return_bytes = None;
    assert_eq!(
        check_character_rules(
            &f,
            0,
            'A',
            F::Unicode {
                columns: Columns::One
            },
            939,
            SignPolicy::Reserved
        ),
        Err(ScreenError::Encoding)
    );
}

/// Independent actual byte observations include long DBCS-sized inputs beyond the old 33-length assumption.
#[test]
fn saved_host_byte_checksums_match_all_actual_acs_observations() {
    let data: Value = serde_json::from_str(include_str!("data/screen-checksum.json")).unwrap();
    let rows = data["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1410);
    for row in rows {
        let kind = if row[0] == 0 {
            SelfCheck::Mod10
        } else {
            SelfCheck::Mod11
        };
        let bytes: Vec<u8> = row[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| u8::try_from(n.as_u64().unwrap()).unwrap())
            .collect();
        assert_eq!(
            self_check_host(&bytes, kind, &ScreenLimits::default()).unwrap(),
            row[2].as_bool().unwrap(),
            "kind{} len{}",
            row[0],
            bytes.len()
        );
    }
}

/// Checksum preflight rejects zero/excess/over-work before traversing or accepting an all-zero shortcut.
#[test]
fn checksum_boundary_costs_nibbles_and_failure_reuse() {
    let l = ScreenLimits::default();
    for kind in [SelfCheck::Mod10, SelfCheck::Mod11] {
        assert_eq!(
            self_check_host(&[], kind, &l),
            Err(ScreenError::InvalidChecksumInput)
        );
        assert_eq!(self_check_host(&[0xff], kind, &l), Ok(true));
        assert_eq!(self_check_host(&[0xfa, 0xff, 0xfe], kind, &l), Ok(true));
        let bytes = vec![0xf0; 256];
        let exact = ScreenLimits {
            max_raw_bytes: 256,
            max_work: 256,
            ..l
        };
        assert_eq!(self_check_host(&bytes, kind, &exact), Ok(true));
        assert_eq!(
            self_check_host(
                &bytes,
                kind,
                &ScreenLimits {
                    max_raw_bytes: 255,
                    ..exact
                }
            ),
            Err(ScreenError::Limit {
                resource: R::RawBytes,
                limit: 255
            })
        );
        assert_eq!(
            self_check_host(
                &bytes,
                kind,
                &ScreenLimits {
                    max_work: 255,
                    ..exact
                }
            ),
            Err(ScreenError::Limit {
                resource: R::Work,
                limit: 255
            })
        );
        assert_eq!(
            self_check_host(
                &[0],
                kind,
                &ScreenLimits {
                    max_raw_bytes: 0,
                    ..l
                }
            ),
            Err(ScreenError::Limit {
                resource: R::RawBytes,
                limit: 0
            })
        );
        assert_eq!(self_check_host(&bytes, kind, &exact), Ok(true));
    }
    assert_eq!(
        self_check_host(b"79927398713", SelfCheck::Mod10, &l),
        Ok(true)
    );
    assert_eq!(
        self_check_host(&[1, 2, 3, 4, 3], SelfCheck::Mod11, &l),
        Ok(true)
    );
    assert_eq!(
        self_check_host(&[1, 2, 3, 4, 4], SelfCheck::Mod11, &l),
        Ok(false)
    );
}

/// Unicode Four is physical metadata, allowed in Only/Pure, and all four slots must fit the field.
#[test]
fn four_column_unicode_forms_require_all_physical_slots() {
    for dbcs in [
        DbcsType::None,
        DbcsType::Only,
        DbcsType::Pure,
        DbcsType::Either,
        DbcsType::Open,
    ] {
        let mut f = field(0);
        f.dbcs = dbcs;
        f.unicode = Some(UnicodeField { ccsid: 1200 });
        f.max_return_bytes = None;
        for slot in [0, 4] {
            assert_eq!(
                check_character_rules(
                    &f,
                    slot,
                    '𠀋',
                    F::Unicode {
                        columns: Columns::Four
                    },
                    37,
                    SignPolicy::Reserved
                ),
                Ok(())
            );
        }
        for slot in [5, 6, 7] {
            assert_eq!(
                check_character_rules(
                    &f,
                    slot,
                    '𠀋',
                    F::Unicode {
                        columns: Columns::Four
                    },
                    37,
                    SignPolicy::Reserved
                ),
                Err(ScreenError::InvalidPosition)
            );
        }
        f.unicode = None;
        assert_eq!(
            check_character_rules(
                &f,
                0,
                '𠀋',
                F::Unicode {
                    columns: Columns::Four
                },
                37,
                SignPolicy::Reserved
            ),
            Err(ScreenError::Encoding)
        );
    }
}

/// Scalar fit uses current input occupation, not a larger immutable display declaration or return-byte setting.
#[test]
fn static_fit_respects_current_input_extent() {
    let mut f = field(0);
    f.input_len = 4;
    f.max_return_bytes = Some(1);
    assert_eq!(
        check_character_rules(&f, 3, 'A', F::Sbcs, 37, SignPolicy::Reserved),
        Ok(())
    );
    assert_eq!(
        check_character_rules(&f, 4, 'A', F::Sbcs, 37, SignPolicy::Reserved),
        Err(ScreenError::InvalidPosition)
    );
    assert_eq!(
        check_character_rules(&f, 5, 'A', F::Sbcs, 37, SignPolicy::Reserved),
        Err(ScreenError::InvalidPosition)
    );
    f.unicode = Some(UnicodeField { ccsid: 1200 });
    assert_eq!(
        check_character_rules(
            &f,
            1,
            '𠀋',
            F::Unicode {
                columns: Columns::Four
            },
            37,
            SignPolicy::Reserved
        ),
        Err(ScreenError::InvalidPosition)
    );
    assert_eq!(
        check_character_rules(
            &f,
            0,
            '𠀋',
            F::Unicode {
                columns: Columns::Four
            },
            37,
            SignPolicy::Reserved
        ),
        Ok(())
    );
    f.input_len = 9;
    assert_eq!(
        check_character_rules(
            &f,
            0,
            'A',
            F::Unicode {
                columns: Columns::One
            },
            37,
            SignPolicy::Reserved
        ),
        Err(ScreenError::InvalidField)
    );
}
