//! Native value-operation tests exclude the later T7 navigation and T8 operator notifier/dispatcher.
use super::*;
use crate::{
    datastream::{
        DisplayConfig, DisplayState,
        frame::{DbcsRole, NlsMarker, Translated, UnicodeRole},
        limits::DisplayLimits,
    },
    protocol::gds::{RecordOptions, build_record},
    screen::{
        attributes::DisplayAttribute, field::DbcsType, limits::ScreenLimits, model::PublicContent,
    },
    terminal_type::ScreenSize,
};
use serde_json::Value;
/// Feed the saved synthetic construction commands through the real native parser before selecting its private cursor.
fn state(row: &Value) -> DisplayState {
    let ccsid = row["ccsid"].as_u64().unwrap() as u32;
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    let body: Vec<u8> = if let Some(body) = row["initial_body"].as_array() {
        body.iter().map(|v| v.as_u64().unwrap() as u8).collect()
    } else {
        let ffw = row["ffw"].as_u64().unwrap() as u16;
        let mut body = vec![
            4,
            64,
            4,
            17,
            0,
            8,
            17,
            1,
            2,
            29,
            (ffw >> 8) as u8,
            ffw as u8,
        ];
        if row["unicode_field"].as_bool().unwrap() {
            body.extend_from_slice(&[144, 4, 145, 176]);
        }
        let length = row["declared_len"].as_u64().unwrap() as u8;
        body.extend_from_slice(&[32, 0, length, 19, 1, 3, 4, 66, 0, 0]);
        body
    };
    s.apply_record(&build_record(2, &body, RecordOptions::default()).unwrap())
        .unwrap();
    s.frame.controls.cursor = row["before"]["cursor"].as_u64().unwrap() as usize;
    s.frame.controls.insert_mode = row["insert_mode"].as_bool().unwrap_or(false);
    s
}
/// Capture only synthetic private values for rollback comparisons; no raw test getter is introduced.
fn host(s: &DisplayState) -> Vec<u8> {
    s.frame.cells.iter().map(|c| c.host).collect()
}
/// The helper receives exactly one operation; no hidden key reset or help/lock gate is being treated as completed dispatcher work.
fn run(s: &mut DisplayState, row: &Value) -> Result<Outcome, DisplayError> {
    let mut ledger = Ledger::new(s.limits, 0).unwrap();
    match row["kind"].as_u64().unwrap_or(0) {
        0 => character(
            &mut s.frame,
            char::from_u32(row["scalar"].as_u64().unwrap() as u32).unwrap(),
            s.config.ccsid,
            &s.limits,
            &mut ledger,
        ),
        1 => delete(&mut s.frame, false, &s.limits, &mut ledger),
        2 => delete(&mut s.frame, true, &s.limits, &mut ledger),
        3 => erase(&mut s.frame, Erase::Eof, &s.limits, &mut ledger),
        4 => erase(&mut s.frame, Erase::Field, &s.limits, &mut ledger),
        5 => erase(&mut s.frame, Erase::Input, &s.limits, &mut ledger),
        _ => panic!("unrecognized synthetic operation"),
    }
}
/// Operator packets are observed source facts; later T8 will materialize the native notification for the same reason.
fn operator(row: &Value) -> Option<u8> {
    let sent = row.get("sent").unwrap_or(&row["input_sends"]);
    sent.as_array()
        .unwrap()
        .first()
        .map(|bytes| bytes[11].as_u64().unwrap() as u8)
}
/// Source's documented plain replacement cases become Encoding, while operator precedence remains unchanged.
fn lossy_plain(row: &Value) -> bool {
    let unicode = row["unicode"]
        .as_bool()
        .or_else(|| row["unicode_field"].as_bool())
        .unwrap();
    if unicode {
        return false;
    }
    let start = row["before"]["cursor"].as_u64().unwrap() as usize;
    let byte = row["after"]["HostPlane"][start].as_u64().unwrap() as u8;
    let text = row["after"]["TextPlane"][start].as_u64().unwrap() as u32;
    // A captured byte that decodes to a different glyph proves the source's lossy plain replacement.
    ts5250_ebcdic::codec_for_ccsid(row["ccsid"].as_u64().unwrap() as u32)
        .unwrap()
        .decode_byte(byte)
        != text
}
/// Compare host values/runtime for the primitive; completion navigation and operator help effects are explicitly outside this test's assertion scope.
fn check(row: &Value) -> bool {
    let mut s = state(row);
    let before = host(&s);
    let result = run(&mut s, row).unwrap();
    if let Some(code) = operator(row) {
        assert_eq!(result, Outcome::Operator { code, cursor: None }, "{}", row);
        assert_eq!(host(&s), before);
        return false;
    }
    if !row["exception"].is_null() || lossy_plain(row) {
        assert_eq!(result, Outcome::Encoding, "{row}");
        assert_eq!(host(&s), before);
        return false;
    }
    assert!(
        matches!(result, Outcome::Accepted { .. }),
        "{result:?}, {row}"
    );
    let unicode = row["unicode"]
        .as_bool()
        .or_else(|| row["unicode_field"].as_bool())
        .unwrap();
    let preserved_sign =
        row["family"] == "signed-insert" && unicode && row["sign"] == 96 && row["scalar"] == 0xff13;
    let expected = row["after"]["HostPlane"].as_array().unwrap();
    if preserved_sign {
        let end = s.frame.fields[0].spec.start
            + crate::datastream::field::effective_input_len(
                &s.frame,
                &s.frame.fields[0].spec,
                &mut Ledger::new(s.limits, 0).unwrap(),
            )
            .unwrap();
        let mut native: Vec<u8> = expected.iter().map(|v| v.as_u64().unwrap() as u8).collect();
        assert_ne!(native[end - 1], 96);
        native[end - 1] = 96;
        assert_eq!(&host(&s)[..native.len()], native);
    } else {
        assert_eq!(
            &host(&s)[..expected.len()],
            expected
                .iter()
                .map(|v| v.as_u64().unwrap() as u8)
                .collect::<Vec<_>>(),
            "{}",
            row
        );
    }
    assert_eq!(
        s.frame.controls.master_mdt,
        row["after"]["masterMDT"].as_bool().unwrap()
    );
    for (field, observed) in s
        .frame
        .fields
        .iter()
        .zip(row["after"]["fields"].as_array().unwrap())
    {
        assert_eq!(field.spec.ffw.raw(), observed[2].as_u64().unwrap() as u16);
        assert_eq!(field.exit_ready, observed[3].as_bool().unwrap());
    }
    assert_eq!(
        s.frame.controls.field_exited,
        row["after"]["fieldExited"].as_bool().unwrap()
    );
    if !matches!(
        result,
        Outcome::Accepted {
            completion: Some(_)
        }
    ) {
        assert_eq!(
            s.frame.controls.cursor,
            row["after"]["cursor"].as_u64().unwrap() as usize
        );
    }
    true
}
/// All2216 gate/delete/erase/insert/signed rows retain independently measured outcomes, with D7/D26 distinctions explicit.
#[test]
fn source_edit_vectors_cover_gates_values_sign_and_operation_specific_lifetimes() {
    let data: Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-edit-vectors.json"
    ))
    .unwrap();
    let rows = data["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2216);
    let mut sign_preserving = 0;
    for row in rows {
        if row["family"] == "signed-insert"
            && row["unicode"] == true
            && row["sign"] == 96
            && row["scalar"] == 0xff13
            && operator(row).is_none()
        {
            sign_preserving += 1;
        }
        check(row);
    }
    assert_eq!(sign_preserving, 8);
}
/// All240 retained case/micro rows exercise actual private editing, rather than only classification tables.
#[test]
fn case_and_micro_vectors_flow_through_real_ordinary_and_unicode_edits() {
    let data: Value = serde_json::from_str(include_str!(
        "../../../tests/data/display-character-case.json"
    ))
    .unwrap();
    let rows = data["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 240);
    for row in rows {
        check(row);
    }
}
/// NLS is position format across42 actual consumer observations, not a glyph role moved by editing (D27/F58).
#[test]
fn nls_format_stays_at_its_original_physical_positions_for_every_edit() {
    let data: Value =
        serde_json::from_str(include_str!("../../../tests/data/display-edit-nls.json")).unwrap();
    let rows = data["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 42);
    for row in rows {
        let mut s = state(row);
        s.frame.controls.insert_mode = row["operation"].as_u64().unwrap() >= 5;
        let before: Vec<_> = s.frame.cells.iter().map(|c| c.nls).collect();
        assert!(matches!(
            run(&mut s, row).unwrap(),
            Outcome::Accepted { .. }
        ));
        assert!(
            s.frame
                .cells
                .iter()
                .zip(before.iter())
                .all(|(a, b)| a.nls == *b)
        );
        let expected: Vec<_> = row["nls_after_rle"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| {
                std::iter::repeat_n(
                    r[1].as_u64().unwrap() as u8,
                    r[0].as_u64().unwrap() as usize,
                )
            })
            .collect();
        assert_eq!(expected.len(), 12);
        for (cell, expected) in s.frame.cells.iter().zip(expected) {
            assert!(
                cell.nls
                    == match expected {
                        0 => None,
                        129 => Some(NlsMarker::Begin),
                        128 => Some(NlsMarker::End),
                        _ => panic!("invalid NLS fact"),
                    }
            );
        }
    }
}

/// Construct native fields through the existing wire producer; later tests use only private pure input helpers.
fn basic(unicode: bool, ccsid: u32, len: u8, ffw: u16) -> DisplayState {
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid,
            alternate: ScreenSize::Size24x80,
        },
        DisplayLimits::default(),
    )
    .unwrap();
    let mut body = vec![
        4,
        64,
        4,
        17,
        0,
        8,
        17,
        1,
        2,
        29,
        (ffw >> 8) as u8,
        ffw as u8,
    ];
    if unicode {
        body.extend_from_slice(&[144, 4, 145, 176]);
    }
    body.extend_from_slice(&[32, 0, len, 19, 1, 3]);
    s.apply_record(&build_record(2, &body, Default::default()).unwrap())
        .unwrap();
    s
}
/// Native typed characters are not a test-only state setter; their complete representation is established by the production helper.
fn type_char(s: &mut DisplayState, ch: char) -> Outcome {
    character(
        &mut s.frame,
        ch,
        s.config.ccsid,
        &s.limits,
        &mut Ledger::new(s.limits, 0).unwrap(),
    )
    .unwrap()
}
/// Ordinary/Unicode text edits preserve later glyphs and retain allUTF16 units in the actual field READ consumer.
#[test]
fn native_scalar_two_wire_four_replacement_and_read_are_whole_glyph_operations() {
    let mut s = basic(true, 1399, 8, 0x4007);
    assert!(matches!(
        type_char(&mut s, '𠀋'),
        Outcome::Accepted { completion: None }
    ));
    let screen = s.screen(&ScreenLimits::default()).unwrap();
    assert_eq!(screen.fields()[0].input_len, 4);
    assert!(screen.fields()[0].ffw.mandatory_fill());
    assert!(matches!(
        screen.snapshot(&ScreenLimits::default()).unwrap().cells()[2].content,
        PublicContent::Glyph {
            ch: '𠀋',
            columns: Columns::Two
        }
    ));
    let mut effects = crate::datastream::effects::Effects::new();
    crate::datastream::reply::field_read(
        &mut s.frame,
        0x72,
        0,
        (1399, &crate::datastream::transaction::Aux::default()),
        &s.limits,
        &mut Ledger::new(s.limits, 0).unwrap(),
        &mut effects,
    )
    .unwrap();
    let effects = effects.into_boxed();
    let crate::datastream::effects::Effect::SendRecord(bytes) = &effects[0] else {
        panic!("reply required")
    };
    assert_eq!(
        &crate::protocol::gds::parse_record(bytes.as_slice())
            .unwrap()
            .data[3..7],
        &[216, 64, 220, 11]
    );
    s.frame.controls.cursor = 3;
    assert!(matches!(type_char(&mut s, 'A'), Outcome::Accepted { .. }));
    assert!(s.frame.cells[2].translated == Translated::Scalar('A'));
    assert!(s.frame.cells[3].translated == Translated::WireUnit(0));
    assert!(s.frame.cells[3].unicode.is_none());
    let mut s = basic(true, 1399, 8, 0x4000);
    let body = [
        4, 17, 0, 0, 17, 1, 3, 21, 0, 12, 217, 84, 64, 0, 4, 176, 216, 64, 220, 11, 21, 0, 10, 217,
        84, 64, 0, 4, 176, 0, 66,
    ];
    s.apply_record(&build_record(2, &body, Default::default()).unwrap())
        .unwrap();
    s.frame.controls.cursor = 5;
    assert!(matches!(type_char(&mut s, '𠀋'), Outcome::Accepted { .. }));
    assert!(s.frame.cells[4].translated == Translated::WireUnit(66));
    let public = s
        .screen(&ScreenLimits::default())
        .unwrap()
        .snapshot(&ScreenLimits::default())
        .unwrap();
    assert!(matches!(
        public.cells()[2].content,
        PublicContent::Glyph {
            ch: '𠀋',
            columns: Columns::Two
        }
    ));
    assert!(matches!(
        public.cells()[4].content,
        PublicContent::Glyph {
            ch: 'B',
            columns: Columns::One
        }
    ));
    assert!(s.frame.cells[5].unicode.is_none());
}
/// ReturnCapacity protects displaced meaningful input rather than clipping the scan to a shorter proposed editable extent.
#[test]
fn unicode_capacity_counts_displaced_prefix_and_new_nul_but_removal_can_recover() {
    let mut s = basic(true, 1399, 8, 0x4000);
    s.apply_record(
        &build_record(
            2,
            &[
                4, 17, 0, 0, 17, 1, 3, 21, 0, 16, 217, 84, 64, 0, 4, 176, 0, 65, 0, 66, 0, 67, 0,
                68,
            ],
            Default::default(),
        )
        .unwrap(),
    )
    .unwrap();
    s.frame.controls.cursor = 2;
    let before = s.frame.cells.clone();
    assert_eq!(type_char(&mut s, '𠀋'), Outcome::ReturnCapacity);
    assert!(s.frame.cells.iter().zip(before.iter()).all(|(a, b)| a == b));
    s.frame.fields[0].spec.max_return_bytes = Some(1);
    assert_eq!(type_char(&mut s, '\0'), Outcome::ReturnCapacity);
    let value = delete(
        &mut s.frame,
        false,
        &s.limits,
        &mut Ledger::new(s.limits, 0).unwrap(),
    )
    .unwrap();
    assert!(matches!(value, Outcome::Accepted { .. }));
    assert!(s.frame.cells[2].translated == Translated::WireUnit(66));
    assert!(matches!(
        erase(
            &mut s.frame,
            Erase::Field,
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap()
        )
        .unwrap(),
        Outcome::Accepted { .. }
    ));
    for cell in &s.frame.cells[2..6] {
        assert_eq!(cell.host, 0);
    }
    for max in [1, 3, 32768, 65535] {
        let mut s = basic(true, 1399, 8, 0x4000);
        s.frame.fields[0].spec.max_return_bytes = Some(max);
        let before = host(&s);
        assert_eq!(type_char(&mut s, '𠀋'), Outcome::ReturnCapacity);
        assert_eq!(host(&s), before);
    }
}
/// A genuine ScalarFFFF remains meaningful; the received filler and an already-overcapacity scalar remain separately recoverable.
#[test]
fn scalar_ffff_and_overcapacity_existing_host_values_keep_native_identity() {
    let mut s = basic(true, 1399, 12, 0x4000);
    assert!(matches!(
        type_char(&mut s, '\u{ffff}'),
        Outcome::Accepted { .. }
    ));
    assert!(s.frame.cells[2].translated == Translated::Scalar('\u{ffff}'));
    let field = s.screen(&ScreenLimits::default()).unwrap().fields()[0];
    assert_eq!(field.input_len, 7);
    let mut e = crate::datastream::effects::Effects::new();
    crate::datastream::reply::field_read(
        &mut s.frame,
        0x72,
        0,
        (1399, &crate::datastream::transaction::Aux::default()),
        &s.limits,
        &mut Ledger::new(s.limits, 0).unwrap(),
        &mut e,
    )
    .unwrap();
    let values = e.into_boxed();
    let crate::datastream::effects::Effect::SendRecord(bytes) = &values[0] else {
        panic!("reply")
    };
    assert_eq!(
        &crate::protocol::gds::parse_record(bytes.as_slice())
            .unwrap()
            .data[3..5],
        &[255, 255]
    );
    let mut s = basic(true, 1399, 2, 0x4000);
    for (index, cell) in s.frame.cells[2..4].iter_mut().enumerate() {
        cell.translated = Translated::Scalar('𠀋');
        cell.dbcs = if index == 0 {
            DbcsRole::Lead
        } else {
            DbcsRole::Trail
        };
        cell.unicode = Some(if index == 0 {
            UnicodeRole::Lead
        } else {
            UnicodeRole::Trail
        });
    }
    assert_eq!(
        crate::datastream::field::effective_input_len(
            &s.frame,
            &s.frame.fields[0].spec,
            &mut Ledger::new(s.limits, 0).unwrap()
        )
        .unwrap(),
        2
    );
    assert!(matches!(
        delete(
            &mut s.frame,
            false,
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap()
        )
        .unwrap(),
        Outcome::Accepted { .. }
    ));
}
/// Complete/MDT handoff is real metadata while T7 navigation and T8 noncharacter flag clearing remain separate consumers.
#[test]
fn modification_runtime_exit_and_start_zero_are_not_reconstructed_from_ffw() {
    let mut s = basic(false, 37, 4, 0x4040);
    for ch in ['A', 'B', 'C'] {
        assert_eq!(
            type_char(&mut s, ch),
            Outcome::Accepted { completion: None }
        );
        assert!(!s.frame.controls.field_exited);
    }
    assert_eq!(
        type_char(&mut s, 'D'),
        Outcome::Accepted { completion: None }
    );
    assert_eq!(s.frame.controls.cursor, 5);
    assert!(s.frame.controls.field_exited);
    assert!(s.frame.fields[0].exit_ready);
    let before = host(&s);
    assert_eq!(
        type_char(&mut s, 'E'),
        Outcome::Operator {
            code: 24,
            cursor: None
        }
    );
    assert_eq!(host(&s), before);
    assert!(matches!(
        delete(
            &mut s.frame,
            false,
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap()
        )
        .unwrap(),
        Outcome::Accepted { .. }
    ));
    assert!(!s.frame.fields[0].exit_ready);
    assert!(s.frame.controls.field_exited);
    let mut s = basic(false, 37, 4, 0x4800);
    s.frame.cells[1].input_mdt = false;
    type_char(&mut s, 'A');
    assert!(!s.frame.cells[1].input_mdt);
    assert!(s.frame.controls.master_mdt);
    let mut s = DisplayState::new(
        DisplayConfig {
            ccsid: 37,
            alternate: ScreenSize::Size24x80,
        },
        Default::default(),
    )
    .unwrap();
    s.apply_record(
        &build_record(
            2,
            &[4, 17, 0, 8, 17, 1, 0, 29, 64, 0, 32, 0, 4],
            Default::default(),
        )
        .unwrap(),
    )
    .unwrap();
    s.frame.controls.cursor = 0;
    assert!(matches!(type_char(&mut s, 'A'), Outcome::Accepted { .. }));
    assert!(s.frame.controls.master_mdt);
    assert!(s.frame.fields[0].spec.ffw.modified());
    assert!(!s.frame.cells[0].input_mdt);
}
/// Every resource/encoding refusal leaves all value cells intact, including hidden content and metadata beyond a replacement span.
#[test]
fn editing_preflights_resources_and_redacts_outcomes_without_value_loss() {
    for working in [
        0,
        8 * size_of::<crate::datastream::frame::PhysicalCell>() - 1,
        8 * size_of::<crate::datastream::frame::PhysicalCell>(),
    ] {
        let mut s = basic(true, 1399, 8, 0x4000);
        let before = s.frame.cells.clone();
        let limits = DisplayLimits {
            max_working_bytes: working,
            ..s.limits
        };
        let result = character(
            &mut s.frame,
            'A',
            1399,
            &limits,
            &mut Ledger::new(limits, 0).unwrap(),
        );
        assert_eq!(
            result.is_ok(),
            working == 8 * size_of::<crate::datastream::frame::PhysicalCell>()
        );
        if result.is_err() {
            assert!(s.frame.cells.iter().zip(before.iter()).all(|(a, b)| a == b));
        }
    }
    let mut s = basic(false, 37, 8, 0x4000);
    let before = s.frame.cells.clone();
    assert_eq!(type_char(&mut s, '一'), Outcome::Encoding);
    assert!(s.frame.cells.iter().zip(before.iter()).all(|(a, b)| a == b));
    let limits = DisplayLimits {
        screen: ScreenLimits {
            max_work: 0,
            ..Default::default()
        },
        ..s.limits
    };
    assert!(
        character(
            &mut s.frame,
            'A',
            37,
            &limits,
            &mut Ledger::new(limits, 0).unwrap()
        )
        .is_err()
    );
    assert!(s.frame.cells.iter().zip(before.iter()).all(|(a, b)| a == b));
    let mut s = basic(true, 1399, 8, 0x4000);
    s.frame.fields[0].spec.attribute = DisplayAttribute::new(39).unwrap();
    s.frame.row1_default = DisplayAttribute::new(39).unwrap();
    s.frame.cells[1].marker = Some(DisplayAttribute::new(39).unwrap());
    s.frame.cells[1].host = 39;
    let outcome = type_char(&mut s, '秘');
    assert!(!format!("{outcome:?}").contains('秘'));
    assert!(
        !s.screen(&ScreenLimits::default())
            .unwrap()
            .text(&ScreenLimits::default())
            .unwrap()
            .contains('秘')
    );
}

/// Narrow Only input is rejected before codec work, and out-of-plane requests never partially mutate state.
#[test]
fn dbcs_class_and_out_of_plane_positions_fail_without_partial_mutation() {
    let mut s = basic(false, 37, 8, 0x4000);
    let before = s.frame.cells.clone();
    s.frame.fields[0].spec.dbcs = DbcsType::Only;
    assert!(matches!(
        character(
            &mut s.frame,
            'A',
            37,
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap()
        ),
        Ok(Outcome::Operator {
            code: 96,
            cursor: None
        })
    ));
    assert!(s.frame.cells.iter().zip(before.iter()).all(|(a, b)| a == b));
    s.frame.fields[0].spec.dbcs = DbcsType::None;
    s.frame.controls.cursor = usize::MAX;
    assert!(
        character(
            &mut s.frame,
            'A',
            37,
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap()
        )
        .is_err()
    );
    assert!(s.frame.cells.iter().zip(before.iter()).all(|(a, b)| a == b));
    s.frame.controls.cursor = 0;
    assert_eq!(
        delete(
            &mut s.frame,
            true,
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap()
        )
        .unwrap(),
        Outcome::Operator {
            code: 5,
            cursor: None
        }
    );
}

/// Removing from any part of a received Four closes the whole glyph and shifts live metadata with following text (D7).
#[test]
fn delete_backspace_and_erase_eof_close_received_four_without_lone_units() {
    for operation in 0..3 {
        let mut s = basic(true, 1399, 8, 0x4000);
        s.apply_record(
            &build_record(
                2,
                &[
                    4, 17, 0, 0, 17, 1, 3, 21, 0, 12, 217, 84, 64, 0, 4, 176, 216, 64, 220, 11, 21,
                    0, 10, 217, 84, 64, 0, 4, 176, 0, 66,
                ],
                Default::default(),
            )
            .unwrap(),
        )
        .unwrap();
        s.frame.controls.cursor = if operation == 1 { 6 } else { 5 };
        let mut ledger = Ledger::new(s.limits, 0).unwrap();
        let result = if operation == 2 {
            erase(&mut s.frame, Erase::Eof, &s.limits, &mut ledger)
        } else {
            delete(&mut s.frame, operation == 1, &s.limits, &mut ledger)
        }
        .unwrap();
        assert!(matches!(result, Outcome::Accepted { .. }));
        if operation == 2 {
            assert_eq!(s.frame.controls.cursor, 5);
            assert!(
                s.frame.cells[2..8]
                    .iter()
                    .all(|c| c.host == 0 && c.unicode.is_none())
            );
        } else {
            assert_eq!(s.frame.controls.cursor, 2);
            assert!(s.frame.cells[2].translated == Translated::WireUnit(66));
            assert!(s.frame.cells[3..8].iter().all(|c| c.unicode.is_none()));
        }
        assert!(
            !s.frame.cells[2..8]
                .iter()
                .any(|c| matches!(c.translated, Translated::WireUnit(0xd800..=0xdfff)))
        );
    }
}

/// Overlapping declared spans must not replay an unchanged suffix from an earlier per-field snapshot.
#[test]
fn erase_input_overlapping_unicode_fields_cannot_resurrect_cleared_values() {
    let mut s = basic(true, 1399, 12, 0x4800);
    let body = [
        4, 17, 0, 0, 17, 1, 3, 193, 194, 195, 196, 197, 198, 17, 1, 4, 29, 72, 0, 144, 4, 145, 176,
        32, 0, 4, 199, 200,
    ];
    s.apply_record(&build_record(2, &body, Default::default()).unwrap())
        .unwrap();
    assert_eq!(s.frame.fields.len(), 2);
    assert_eq!(
        (s.frame.fields[0].spec.start, s.frame.fields[0].spec.len),
        (2, 12)
    );
    assert_eq!(
        (s.frame.fields[1].spec.start, s.frame.fields[1].spec.len),
        (4, 4)
    );
    assert_eq!(s.frame.cells[7].host, 198);
    let before = s.frame.cells.clone();
    assert!(matches!(
        erase(
            &mut s.frame,
            Erase::Input,
            &s.limits,
            &mut Ledger::new(s.limits, 0).unwrap()
        )
        .unwrap(),
        Outcome::Accepted { completion: None }
    ));
    assert!(
        s.frame.cells[2..8]
            .iter()
            .all(|cell| cell.host == 0 && cell.unicode.is_none())
    );
    assert!(
        s.frame.cells[..2]
            .iter()
            .zip(&before[..2])
            .all(|(a, b)| a == b)
    );
    assert!(
        s.frame.cells[8..]
            .iter()
            .zip(&before[8..])
            .all(|(a, b)| a == b)
    );
}

/// A field cannot erase the low half of a Four whose lead belongs outside its writable declaration.
#[test]
fn field_erase_refuses_a_left_boundary_inside_a_received_four_before_mutation() {
    for kind in [Erase::Field, Erase::Input, Erase::Eof] {
        let mut s = basic(true, 1399, 8, 0x4800);
        s.apply_record(
            &build_record(
                2,
                &[
                    4, 64, 4, 17, 0, 8, 17, 1, 4, 29, 72, 0, 144, 4, 145, 176, 32, 0, 8, 19, 1, 5,
                ],
                Default::default(),
            )
            .unwrap(),
        )
        .unwrap();
        s.apply_record(
            &build_record(
                2,
                &[
                    4, 17, 0, 0, 17, 1, 3, 21, 0, 12, 217, 84, 64, 0, 4, 176, 216, 64, 220, 11,
                ],
                Default::default(),
            )
            .unwrap(),
        )
        .unwrap();
        s.frame.controls.cursor = 4;
        assert_eq!(s.frame.fields[0].spec.start, 4);
        assert_eq!(
            glyph_span(&s.frame, 4, &mut Ledger::new(s.limits, 0).unwrap()).unwrap(),
            Span { start: 2, end: 6 }
        );
        let before = s.frame.cells.clone();
        assert_eq!(
            erase(
                &mut s.frame,
                kind,
                &s.limits,
                &mut Ledger::new(s.limits, 0).unwrap()
            )
            .unwrap(),
            Outcome::Operator {
                code: 18,
                cursor: None
            }
        );
        assert!(s.frame.cells.iter().zip(before.iter()).all(|(a, b)| a == b));
        assert_eq!(s.frame.controls.cursor, 4);
    }
}
