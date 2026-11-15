//! Complete record application is a scratch transaction; unsupported commands publish no prefix result.
use super::{
    DisplayState,
    commands::Reader,
    error::{DisplayError, DisplayResource as D, UnsupportedFeature},
    frame::retained_bytes,
    limits::Ledger,
    projection, write,
};
use crate::{protocol::gds, screen::model::Screen};

/// Current WTD application returns an owned immutable screen; future effects are added with real control support.
pub struct Applied {
    pub screen: Screen,
}
impl std::fmt::Debug for Applied {
    /// Diagnostics retain only the same safe screen metadata as a normal projection.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Applied")
            .field("screen", &self.screen)
            .finish()
    }
}
impl DisplayState {
    /// Apply supported WTD records atomically; no new state is committed until projection and all budgets succeed.
    pub fn apply_record(&mut self, record: &[u8]) -> Result<Applied, DisplayError> {
        self.limits.check(D::InputBytes, record.len())?;
        let parsed = gds::parse_record_core(record).map_err(|_| DisplayError::MalformedRecord)?;
        if parsed.flag2 != 0 || parsed.raw_flag1 != 0 {
            return Err(DisplayError::UnsupportedFeature(
                UnsupportedFeature::RecordHeader,
            ));
        }
        if parsed.opcode != 2 {
            return Err(DisplayError::UnsupportedFeature(UnsupportedFeature::Opcode));
        }
        let original = retained_bytes(
            &self.limits,
            self.frame.cells.len(),
            self.frame.fields.len(),
        )?;
        let mut ledger = Ledger::new(self.limits, original)?;
        let mut scratch = self.frame.scratch(&self.limits, &mut ledger)?;
        scratch.controls.keyboard_changed = false;
        scratch.controls.pending_cc2 = 0;
        let base = record.len() - parsed.data.len();
        let mut reader = Reader::new(parsed.data, base);
        while reader.remaining() > 0 && reader.peek(&mut ledger)? != 4 {
            reader.byte(&mut ledger)?;
        }
        if reader.remaining() == 0 {
            return Err(DisplayError::MalformedRecord);
        }
        while reader.remaining() > 0 {
            let offset = reader.offset();
            if reader.byte(&mut ledger)? != 4 {
                return Err(DisplayError::InvalidOrder { offset });
            }
            let command = reader.byte(&mut ledger)?;
            ledger.command()?;
            if command != 0x11 {
                return Err(DisplayError::UnsupportedFeature(
                    UnsupportedFeature::Command,
                ));
            }
            write::wtd(
                &mut reader,
                &mut scratch,
                &self.limits,
                &mut ledger,
                self.config.ccsid,
            )?;
        }
        write::finalize(&mut scratch, &mut ledger)?;
        retained_bytes(&self.limits, scratch.cells.len(), scratch.fields.len())?;
        // The projection reservation covers Screen's header; Applied currently contains exactly that header.
        let extra = size_of::<Applied>() - size_of::<Screen>();
        ledger.reserve(extra)?;
        let screen = projection::project(&scratch, self.config, &self.limits, &mut ledger)?;
        self.frame = scratch;
        Ok(Applied { screen })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, limits::DisplayLimits},
        protocol::gds::{RecordOptions, build_record},
        screen::limits::ScreenLimits,
        terminal_type::ScreenSize,
    };
    use serde_json::Value;

    /// Expand only saved numeric planes; this does not call ACS or recreate expected state from native output.
    fn expand(row: &Value, key: &str) -> Vec<u16> {
        row[key]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| {
                std::iter::repeat_n(
                    r[1].as_u64().unwrap() as u16,
                    r[0].as_u64().unwrap() as usize,
                )
            })
            .collect()
    }
    /// Check private host retention and actual control values without exposing test-only public APIs.
    fn check_case(row: &Value) {
        let input: Vec<u8> = row["input"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        let record = build_record(2, &input, RecordOptions::default()).unwrap();
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            DisplayLimits::default(),
        )
        .unwrap();
        let applied = state
            .apply_record(&record)
            .unwrap_or_else(|e| panic!("case {}: {e}", row["id"]));
        assert_eq!(
            state
                .frame
                .cells
                .iter()
                .map(|c| u16::from(c.host))
                .collect::<Vec<_>>(),
            expand(row, "HostPlane"),
            "host {}",
            row["id"]
        );
        assert_eq!(
            state.frame.controls.cursor,
            row["cursor"].as_u64().unwrap() as usize,
            "cursor {}",
            row["id"]
        );
        assert_eq!(
            state.frame.controls.write_address,
            row["sba"].as_u64().unwrap() as usize,
            "sba {}",
            row["id"]
        );
        assert_eq!(
            state.frame.controls.keyboard_locked,
            row["keyboardLocked"].as_bool().unwrap(),
            "lock {}",
            row["id"]
        );
        assert_eq!(
            state.frame.controls.ic.map(|v| v as i64).unwrap_or(-1),
            row["WTD_IC_addr"].as_i64().unwrap(),
            "ic {}",
            row["id"]
        );
        assert_eq!(
            state.frame.controls.mc.map(|v| v as i64).unwrap_or(-1),
            row["WTD_MC_addr"].as_i64().unwrap(),
            "mc {}",
            row["id"]
        );
        assert_eq!(
            state.frame.controls.pending_cc2,
            row["pendingCCbyte2"].as_u64().unwrap() as u8,
            "pendingCC2 {}",
            row["id"]
        );
        for (i, key) in ["SOH_Byte5", "SOH_Byte6", "SOH_Byte7"]
            .into_iter()
            .enumerate()
        {
            if let Some(value) = row[key].as_i64() {
                assert_eq!(state.frame.controls.pf_keys[i], value as u8);
            }
        }
        assert_eq!(
            state.frame.controls.message_row,
            row["SOH_msgline_num"].as_u64().unwrap() as usize
        );
        let fields: Vec<[usize; 3]> = state
            .frame
            .fields
            .iter()
            .map(|f| {
                [
                    f.spec.start,
                    f.spec.start + f.spec.len - 1,
                    usize::from(f.spec.ffw.raw()),
                ]
            })
            .collect();
        let expected: Vec<[usize; 3]> = row["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                [
                    f[0].as_u64().unwrap() as usize,
                    f[1].as_u64().unwrap() as usize,
                    f[2].as_u64().unwrap() as usize,
                ]
            })
            .collect();
        assert_eq!(fields, expected, "fields {}", row["id"]);
        let public = applied.screen.snapshot(&ScreenLimits::default()).unwrap();
        match row["id"].as_str().unwrap() {
            "sf_hidden_to_visible" => assert!(matches!(
                public.cells()[82].content,
                crate::screen::model::PublicContent::Glyph { ch: 'A', .. }
            )),
            "sf_before_hidden" => assert_eq!(
                public.cells()[82].content,
                crate::screen::model::PublicContent::Blank
            ),
            "sf_zero_then_visible_marker" => assert!(matches!(
                public.cells()[1].content,
                crate::screen::model::PublicContent::Glyph { ch: 'B', .. }
            )),
            "sf_zero_then_hidden_marker" => assert_eq!(
                public.cells()[1].content,
                crate::screen::model::PublicContent::Blank
            ),
            _ => (),
        }
        assert_eq!(applied.screen.geometry(), state.frame.geometry);
    }
    /// Initial-state targets avoid treating explicit CU as constructor behavior.
    #[test]
    fn wtd_and_field_updates_match_independent_initial_state_numeric_targets() {
        let mut count = 0;
        for source in [
            include_str!("../../tests/data/display-wtd-initial.json"),
            include_str!("../../tests/data/display-field-initial.json"),
        ] {
            let data: Value = serde_json::from_str(source).unwrap();
            for row in data["cases"].as_array().unwrap() {
                check_case(row);
                count += 1;
            }
        }
        assert_eq!(count, 49);
    }
    /// Boundary targets distinguish accepted orders from intentionally unsupported extensions and safe failures.
    #[test]
    fn soh_erase_sba_and_reused_attribute_boundaries_are_explicit() {
        let data: Value = serde_json::from_str(include_str!(
            "../../tests/data/display-order-boundaries.json"
        ))
        .unwrap();
        let mut ok = 0;
        let mut refused = 0;
        for row in data["cases"].as_array().unwrap() {
            let id = row["id"].as_str().unwrap();
            let expected = match id {
                "soh_len_5" | "soh_len_6" => Some("unsupported"),
                "sba_zero_then_text" | "sba_zero_end" | "ea_double" => Some("address"),
                "ea_1" | "ea_2" | "ea_5" => Some("order"),
                _ => None,
            };
            if let Some(kind) = expected {
                let input: Vec<u8> = row["input"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_u64().unwrap() as u8)
                    .collect();
                let mut state = DisplayState::new(
                    DisplayConfig {
                        ccsid: 37,
                        alternate: ScreenSize::Size24x80,
                    },
                    DisplayLimits::default(),
                )
                .unwrap();
                let result =
                    state.apply_record(&build_record(2, &input, RecordOptions::default()).unwrap());
                match kind {
                    "unsupported" => {
                        assert!(matches!(result, Err(DisplayError::UnsupportedFeature(_))))
                    }
                    "address" => {
                        assert!(matches!(result, Err(DisplayError::InvalidAddress { .. })))
                    }
                    _ => assert!(matches!(result, Err(DisplayError::InvalidOrder { .. }))),
                }
                assert!(state.frame.cells.iter().all(|c| c.host == 0));
                refused += 1;
            } else {
                check_case(row);
                ok += 1;
            }
        }
        assert_eq!((ok, refused), (13, 8));
    }
}

#[cfg(test)]
mod transaction_tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, frame::retained_bytes, limits::DisplayLimits},
        protocol::gds::{RecordOptions, build_record},
        screen::{limits::ScreenLimits, model::CellSpec},
        terminal_type::ScreenSize,
    };

    /// Exact working reservation includes original owner, complete scratch, and the owned Applied projection.
    #[test]
    fn transaction_reserves_simultaneous_ownership_before_commit() {
        let limits = DisplayLimits::default();
        let retained = retained_bytes(&limits, 1920, 0).unwrap();
        let output = size_of::<Applied>() + 1920 * (size_of::<CellSpec>() + size_of::<bool>());
        let record = build_record(2, &[4, 17, 0, 0, 193], RecordOptions::default()).unwrap();
        for (working, ok) in [
            (2 * retained + output, true),
            (2 * retained + output - 1, false),
        ] {
            let mut state = DisplayState::new(
                DisplayConfig {
                    ccsid: 37,
                    alternate: ScreenSize::Size24x80,
                },
                DisplayLimits {
                    max_working_bytes: working,
                    ..limits
                },
            )
            .unwrap();
            assert_eq!(state.apply_record(&record).is_ok(), ok);
            assert_eq!(state.frame.cells[0].host, if ok { 193 } else { 0 });
        }
    }

    /// A later local zero mask clears earlier no-default-move, while IC cancels a pending MC independently.
    #[test]
    fn zero_wcc_cursor_state_and_soh_clear_keep_their_actual_lifetimes() {
        let limits = DisplayLimits::default();
        let mut state = DisplayState::new(
            DisplayConfig {
                ccsid: 37,
                alternate: ScreenSize::Size24x80,
            },
            limits,
        )
        .unwrap();
        let body = [4, 17, 0, 0, 193, 4, 17, 0, 0, 29, 64, 0, 136, 255, 32, 0, 4];
        state
            .apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
            .unwrap();
        assert_eq!(state.frame.controls.pending_cc2, 0);
        assert_eq!(state.frame.controls.cursor, 1);
        assert!(state.frame.navigation.cursor_progress);
        let body = [4, 17, 0, 0, 20, 2, 3, 19, 3, 4, 193];
        state
            .apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
            .unwrap();
        assert_eq!(state.frame.controls.ic, Some(163));
        assert_eq!(state.frame.controls.mc, None);
        assert_eq!(state.frame.controls.home, 163);
        let body = [4, 17, 0, 0, 1, 7, 16, 0, 0, 12, 129, 64, 2];
        state
            .apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
            .unwrap();
        assert!(state.frame.fields.is_empty());
        assert!(state.frame.navigation.cursor_progress);
        assert!(state.frame.controls.cursor_move_input);
        assert_eq!(state.frame.controls.pf_keys, [129, 64, 2]);
        assert_eq!(state.frame.controls.message_row, 12);
        assert_eq!(state.frame.controls.ic, None);
        assert_eq!(state.frame.controls.mc, None);
        assert!(state.screen(&ScreenLimits::default()).is_ok());
    }
}

#[cfg(test)]
mod literal_boundary_tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, limits::DisplayLimits},
        protocol::gds::{RecordOptions, build_record},
        terminal_type::ScreenSize,
    };
    use serde_json::Value;
    /// Expand recorded numeric planes without applying a native text conversion to their expected values.
    fn plane(row: &Value, key: &str) -> Vec<u16> {
        row[key]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| {
                std::iter::repeat_n(
                    r[1].as_u64().unwrap() as u16,
                    r[0].as_u64().unwrap() as usize,
                )
            })
            .collect()
    }
    /// Control display facts are distinct from generic EBCDIC codec mappings and raw-byte identity.
    #[test]
    fn all_literal_controls_preserve_raw_with_the_limited_first07_exception() {
        let data: Value =
            serde_json::from_str(include_str!("../../tests/data/display-controls.json")).unwrap();
        let mut count = 0;
        let mut exceptions = 0;
        for row in data["cases"].as_array().unwrap() {
            let body: Vec<u8> = row["input"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_u64().unwrap() as u8)
                .collect();
            let limits = DisplayLimits::default();
            let mut state = DisplayState::new(
                DisplayConfig {
                    ccsid: 37,
                    alternate: ScreenSize::Size24x80,
                },
                limits,
            )
            .unwrap();
            let applied = state
                .apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
                .unwrap();
            let observed = plane(row, "HostPlane");
            let actual: Vec<u16> = state
                .frame
                .cells
                .iter()
                .map(|c| u16::from(c.host))
                .collect();
            if row["TextPlane"][0][1] == 127 && observed[0] == 32 {
                assert_eq!(actual[0], 7);
                assert_eq!(&actual[1..], &observed[1..]);
                exceptions += 1;
            } else {
                assert_eq!(actual, observed);
            }
            let expected: String = plane(row, "TextPlane")
                .into_iter()
                .map(|u| {
                    if u == 0 {
                        ' '
                    } else {
                        char::from_u32(u32::from(u)).unwrap()
                    }
                })
                .collect();
            assert_eq!(
                applied.screen.text(&limits.screen).unwrap(),
                expected,
                "{}",
                row["id"]
            );
            count += 1;
        }
        assert_eq!(count, 36);
        assert_eq!(exceptions, 3);
    }
    /// Literal/TD runs reject end overflow atomically; a real order boundary permits the next run to start at zero.
    #[test]
    fn final_plane_runs_and_erase_addresses_match_the_saved_boundaries() {
        let data: Value =
            serde_json::from_str(include_str!("../../tests/data/display-plane-end.json")).unwrap();
        let mut pass = 0;
        let mut refused = 0;
        for row in data["cases"].as_array().unwrap() {
            let body: Vec<u8> = row["input"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_u64().unwrap() as u8)
                .collect();
            let limits = DisplayLimits::default();
            let mut state = DisplayState::new(
                DisplayConfig {
                    ccsid: 37,
                    alternate: ScreenSize::Size24x80,
                },
                limits,
            )
            .unwrap();
            let result =
                state.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap());
            if row["exception"].is_null() {
                result.unwrap();
                assert_eq!(
                    state
                        .frame
                        .cells
                        .iter()
                        .map(|c| u16::from(c.host))
                        .collect::<Vec<_>>(),
                    plane(row, "HostPlane")
                );
                assert_eq!(
                    state.frame.controls.write_address,
                    row["sba"].as_u64().unwrap() as usize
                );
                pass += 1;
            } else {
                assert!(matches!(result, Err(DisplayError::InvalidAddress { .. })));
                assert!(state.frame.cells.iter().all(|c| c.host == 0));
                refused += 1;
            }
        }
        assert_eq!((pass, refused), (6, 3));
    }
}

#[cfg(test)]
mod codepage_tests {
    use super::*;
    use crate::{
        datastream::{DisplayConfig, limits::DisplayLimits},
        protocol::gds::{RecordOptions, build_record},
        terminal_type::ScreenSize,
    };
    use serde_json::Value;
    /// Actual display normalization is checked across every byte on verified code pages, separately from codec tables.
    #[test]
    fn all_verified_display_bytes_match_numeric_text_and_preserve_native_raw_identity() {
        let data: Value =
            serde_json::from_str(include_str!("../../tests/data/display-bytes.json")).unwrap();
        let mut accepted = 0;
        let mut deferred = 0;
        let mut retained = 0;
        assert_eq!(data["codepages"].as_array().unwrap().len(), 5);
        for cp in data["codepages"].as_array().unwrap() {
            let ccsid = cp["ccsid"].as_u64().unwrap() as u32;
            assert_eq!(cp["rows"].as_array().unwrap().len(), 256);
            for (index, row) in cp["rows"].as_array().unwrap().iter().enumerate() {
                let byte = row[0].as_u64().unwrap() as u8;
                assert_eq!(usize::from(byte), index);
                assert!(row[5].is_null());
                let limits = DisplayLimits::default();
                let mut state = DisplayState::new(
                    DisplayConfig {
                        ccsid,
                        alternate: ScreenSize::Size24x80,
                    },
                    limits,
                )
                .unwrap();
                let result = state.apply_record(
                    &build_record(2, &[4, 17, 0, 0, 16, 0, 1, byte], RecordOptions::default())
                        .unwrap(),
                );
                if matches!(ccsid, 930 | 939 | 1399) && matches!(byte, 14 | 15) {
                    assert!(matches!(
                        result,
                        Err(DisplayError::UnsupportedFeature(
                            UnsupportedFeature::DbcsProjection
                        ))
                    ));
                    deferred += 1;
                    continue;
                }
                let applied =
                    result.unwrap_or_else(|error| panic!("ccsid{ccsid} byte{byte}: {error}"));
                let actual_ch = applied
                    .screen
                    .text(&limits.screen)
                    .unwrap()
                    .chars()
                    .next()
                    .unwrap() as u32;
                if byte == 7 && matches!(ccsid, 930 | 939 | 1399) {
                    assert_eq!(row[2], 32); // Actual PS loses the DEL after its Host0 rewrite and retranslation.
                    assert_eq!(row[4], 127); // Independent CodePage preserves the original raw07 meaning.
                    assert_eq!(actual_ch, 127); // D13 preserves both host07 and DEL, exactly this measured exception.
                } else {
                    assert_eq!(
                        actual_ch,
                        row[2].as_u64().unwrap() as u32,
                        "ccsid{ccsid} byte{byte}"
                    );
                }
                if byte == 7 {
                    assert_eq!(row[1], 32);
                    assert_eq!(state.frame.cells[0].host, 7);
                    retained += 1;
                } else {
                    assert_eq!(
                        u64::from(state.frame.cells[0].host),
                        row[1].as_u64().unwrap()
                    );
                }
                accepted += 1;
            }
        }
        assert_eq!((accepted, deferred, retained), (1274, 6, 5));
    }
}
