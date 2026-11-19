//! Native command, physical placement and safety contracts. No Node/JS representation parity.
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use ts5250_scs::{ScsDecoder, model::*};
#[path = "support/projection.rs"]
mod projection;
fn bytes(value: &Value) -> Vec<u8> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| u8::try_from(v.as_u64().unwrap()).unwrap())
        .collect()
}

fn assert_scalar_raw(pages: &[LogicalPage]) {
    for page in pages {
        let raw = page
            .raw
            .as_ref()
            .expect("decoder publishes native character metadata");
        assert_eq!(raw.len(), page.lines.len());
        for (raw, line) in raw.iter().zip(&page.lines) {
            assert_eq!(raw.len(), line.chars().count());
        }
    }
}
#[test]
fn independent_command_targets_preserve_prints_scaling_and_control_boundaries() {
    let fixture: Value =
        serde_json::from_str(include_str!("data/native-command-targets.json")).unwrap();
    let mut checks = 0;
    for case in fixture["cases"].as_array().unwrap() {
        let mut decoder = ScsDecoder::new(case["ccsid"].as_u64().unwrap() as u32).unwrap();
        let jobs: Vec<_> = case["jobs"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, input)| {
                let pages = decoder.decode(&bytes(input)).unwrap();
                assert_scalar_raw(&pages);
                assert_eq!(
                    pages.len() as u64,
                    case["expected_page_counts"][i].as_u64().unwrap(),
                    "{}",
                    case["id"]
                );
                json!(pages.iter().map(projection::page).collect::<Vec<_>>())
            })
            .collect();
        let jobs = json!(jobs);
        for check in case["checks"].as_array().unwrap() {
            let actual = jobs
                .pointer(check["pointer"].as_str().unwrap())
                .unwrap_or(&Value::Null);
            if let Some(expected) = check.get("equal") {
                assert_eq!(actual, expected, "{} {}", case["id"], check["pointer"]);
            } else {
                assert_eq!(
                    actual.as_array().unwrap().len() as u64,
                    check["length"].as_u64().unwrap()
                );
            }
            checks += 1;
        }
    }
    assert_eq!(checks, 247);
}
#[test]
fn independent_eof_targets_preserve_next_job_spcc_without_partial_commands() {
    let fixture: Value =
        serde_json::from_str(include_str!("data/native-eof-targets.json")).unwrap();
    let mut count = 0;
    for case in fixture["cases"].as_array().unwrap() {
        let mut decoder = ScsDecoder::new(fixture["ccsid"].as_u64().unwrap() as u32).unwrap();
        let warnings = Arc::new(Mutex::new(Vec::new()));
        let sink = warnings.clone();
        decoder.set_warning_sink(Some(Arc::new(move |message| {
            sink.lock().unwrap().push(message.to_owned())
        })));
        let actual: Vec<_> = [bytes(&case["input"]), bytes(&fixture["sentinel"])]
            .iter()
            .map(|input| {
                let pages = decoder.decode(input).unwrap();
                assert_scalar_raw(&pages);
                json!(
                    pages
                        .iter()
                        .map(|page| {
                            let mut value = projection::page(page);
                            value.as_object_mut().unwrap().remove("raw");
                            value
                        })
                        .collect::<Vec<_>>()
                )
            })
            .collect();
        assert_eq!(
            json!(actual),
            fixture["expectations"][case["expectation"].as_u64().unwrap() as usize]["jobs"],
            "{}",
            case["id"]
        );
        assert!(warnings.lock().unwrap().is_empty());
        count += 1;
    }
    assert_eq!(count, 1132);
}
#[test]
fn history_keeps_preceding_prints_and_wide_replacement_clears_only_semantic_raw() {
    let pages = ScsDecoder::new(939)
        .unwrap()
        .decode(&[0x81, 14, 13, 0x45, 0x79, 15])
        .unwrap();
    assert_eq!(pages[0].lines, ["機"]);
    assert_eq!(pages[0].raw.as_ref().unwrap()[0], [None]);
    let glyphs = &pages[0].paint.as_ref().unwrap()[0].as_ref().unwrap().glyphs;
    assert_eq!(glyphs.len(), 2);
    assert_eq!(glyphs[0].text, 'a');
    assert_eq!(glyphs[0].raw, Some(129));
    assert_eq!(glyphs[1].text, '機');
    assert_eq!(glyphs[1].raw, None);
    assert!(pages[0].decor.is_none());
    let pages = ScsDecoder::new(939)
        .unwrap()
        .decode(&[14, 0x45, 0x79, 15, 13, 5, 0xc1])
        .unwrap();
    assert_eq!(
        pages[0].paint.as_ref().unwrap()[0]
            .as_ref()
            .unwrap()
            .glyphs
            .len(),
        2
    );
    let mut repeated = vec![];
    for _ in 0..8192 {
        repeated.extend([13, 0xc1]);
    }
    assert_eq!(
        ScsDecoder::new(37).unwrap().decode(&repeated).unwrap()[0]
            .paint
            .as_ref()
            .unwrap()[0]
            .as_ref()
            .unwrap()
            .glyphs
            .len(),
        8192
    );
}
#[test]
fn decoder_budgets_are_cumulative_and_native_text_uses_utf8_bytes() {
    for (limits, input, resource, limit) in [
        (
            ScsLimits {
                max_input_bytes: 0,
                ..ScsLimits::default()
            },
            vec![193],
            Resource::InputBytes,
            0,
        ),
        (
            ScsLimits {
                max_pages: 1,
                ..ScsLimits::default()
            },
            vec![12, 12],
            Resource::Pages,
            1,
        ),
        (
            ScsLimits {
                max_materialized_cells: 1,
                ..ScsLimits::default()
            },
            vec![193, 12, 193],
            Resource::MaterializedCells,
            1,
        ),
        (
            ScsLimits {
                max_recorded_glyphs: 1,
                ..ScsLimits::default()
            },
            vec![193, 12, 193],
            Resource::RecordedGlyphs,
            1,
        ),
        (
            ScsLimits {
                max_row_slots: 1,
                ..ScsLimits::default()
            },
            vec![193, 21, 193],
            Resource::RowSlots,
            1,
        ),
        (
            ScsLimits {
                max_output_text_bytes: 2,
                ..ScsLimits::default()
            },
            vec![14, 13, 0x45, 0x79, 15],
            Resource::OutputTextBytes,
            2,
        ),
    ] {
        let mut decoder = ScsDecoder::with_limits(939, limits).unwrap();
        assert_eq!(
            decoder.decode(&input),
            Err(ScsError::LimitExceeded { resource, limit })
        );
        assert!(decoder.decode(&[]).unwrap().is_empty());
    }
    let pages = ScsDecoder::with_limits(
        939,
        ScsLimits {
            max_output_text_bytes: 3,
            ..ScsLimits::default()
        },
    )
    .unwrap()
    .decode(&[14, 13, 0x45, 0x79, 15])
    .unwrap();
    assert_eq!(pages[0].lines, ["機"]);
}

#[test]
fn rule_and_shift_budgets_are_cumulative_before_amplified_row_growth() {
    let horizontal = [43, 253, 8, 0, 0, 128, 0, 0, 0, 144];
    let vertical = [43, 253, 6, 0, 0, 64, 0, 144, 21, 43, 253, 2, 0];
    for (input, limit) in [
        (vec![14, 15], 1),
        (horizontal.to_vec(), 1),
        (horizontal.into_iter().chain(horizontal).collect(), 2),
        (vertical.to_vec(), 2),
    ] {
        assert_eq!(
            ScsDecoder::with_limits(
                939,
                ScsLimits {
                    max_decor_records: limit,
                    ..ScsLimits::default()
                }
            )
            .unwrap()
            .decode(&input),
            Err(ScsError::LimitExceeded {
                resource: Resource::DecorRecords,
                limit
            })
        );
    }
    let mut input = vec![43, 253, 6, 0, 0, 64, 0, 144];
    input.extend(std::iter::repeat_n(21, 32766));
    input.extend([43, 253, 2, 0]);
    assert_eq!(
        ScsDecoder::with_limits(
            939,
            ScsLimits {
                max_decor_records: 2,
                ..ScsLimits::default()
            }
        )
        .unwrap()
        .decode(&input),
        Err(ScsError::LimitExceeded {
            resource: Resource::DecorRecords,
            limit: 2
        })
    );
    let page = ScsDecoder::new(939)
        .unwrap()
        .decode(&horizontal)
        .unwrap()
        .remove(0);
    let rule = &page.decor.as_ref().unwrap()[0]
        .as_ref()
        .unwrap()
        .h
        .as_ref()
        .unwrap()[0];
    assert_eq!(rule.x1, 0.0);
    assert_eq!(rule.x2, 1.0);
    assert_eq!(rule.style.weight, RuleWeight::Thin);
}
#[test]
fn warning_panic_and_failed_job_keep_only_processed_session_spcc() {
    let mut decoder = ScsDecoder::new(939).unwrap();
    decoder.set_warning_sink(Some(Arc::new(|_| panic!("synthetic callback"))));
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || decoder.decode(&[43, 253, 4, 3, 0, 0, 43, 7])
        ))
        .is_err()
    );
    decoder.set_warning_sink(None);
    assert_eq!(
        decoder.decode(&[14, 69, 121, 15, 193]).unwrap()[0].lines,
        ["機A"]
    );
    let mut decoder = ScsDecoder::with_limits(
        939,
        ScsLimits {
            max_recorded_glyphs: 1,
            ..ScsLimits::default()
        },
    )
    .unwrap();
    assert!(decoder.decode(&[43, 253, 4, 3, 0, 0, 193, 194]).is_err());
    assert_eq!(decoder.decode(&[14, 69, 121, 15]).unwrap()[0].lines, ["機"]);
    let page = ScsDecoder::new(939)
        .unwrap()
        .decode(&[43, 253, 4, 3, 0, 0, 14, 69, 121, 15, 52, 192, 2, 193])
        .unwrap()
        .remove(0);
    assert_eq!(page.lines, ["機A"]);
    let glyphs = &page.paint.as_ref().unwrap()[0].as_ref().unwrap().glyphs;
    assert_eq!((glyphs[0].x, glyphs[1].x), (0.0, 1.0));
    assert_eq!(
        (glyphs[0].columns, glyphs[1].columns),
        (GlyphColumns::Dbcs2, GlyphColumns::Sbcs1)
    );
}

#[test]
fn native_raw_follows_scalar_text_across_width_changes_dbcs_and_overprints() {
    let page = ScsDecoder::new(37)
        .unwrap()
        .decode(&[0xb5, 0x81, 0x82])
        .unwrap()
        .remove(0);
    assert_eq!(page.lines, ["§ab"]);
    assert_eq!(
        page.raw.as_ref().unwrap()[0],
        [Some(181), Some(129), Some(130)]
    );
    let shown: String = ts5250_scs::report_line_segs(
        &page.lines[0],
        &page.raw.as_ref().unwrap()[0],
        Some(ts5250_scs::SbcsReading::Kana),
    )
    .into_iter()
    .map(|seg| match seg {
        ts5250_scs::ReportSeg::Text { text, alt } => alt.unwrap_or(text),
        ts5250_scs::ReportSeg::Wide { text } => text,
    })
    .collect();
    assert_eq!(shown, "vｱｲ");
    assert_eq!(
        page.paint.as_ref().unwrap()[0]
            .as_ref()
            .unwrap()
            .glyphs
            .iter()
            .map(|g| g.columns)
            .collect::<Vec<_>>(),
        [GlyphColumns::Sbcs1; 3]
    );
    // B5 reads as narrow v/halfwidth katakana; it does not need paint with CCSID930.
    let page = ScsDecoder::new(930)
        .unwrap()
        .decode(&[0xb5])
        .unwrap()
        .remove(0);
    assert_eq!(page.lines, ["v"]);
    assert!(page.paint.is_none());
    // 930 A0 is narrow tilde; its Latin alternate U+203E is wide in the shared width table.
    assert_eq!(ts5250_ebcdic::katakana_char(160), 126);
    assert_eq!(ts5250_ebcdic::latin_char(160), 8254);
    let page = ScsDecoder::new(930)
        .unwrap()
        .decode(&[160])
        .unwrap()
        .remove(0);
    assert_eq!(page.lines, ["~"]);
    assert!(page.paint.as_ref().unwrap()[0].is_some());

    let page = ScsDecoder::new(939)
        .unwrap()
        .decode(&[0x81, 14, 0x45, 0x79, 15, 0x82, 64, 64])
        .unwrap()
        .remove(0);
    assert_eq!(page.lines, ["a 機 b"]);
    assert_eq!(
        page.raw.as_ref().unwrap()[0],
        [Some(129), None, None, None, Some(130)]
    );
    assert_scalar_raw(std::slice::from_ref(&page));
    // A built-in DBCS supplementary mapping remains one scalar and one None metadata slot.
    let codec = ts5250_ebcdic::codec_for_ccsid(1399).unwrap();
    let pair = codec.encode_dbcs_char(0x2000b).unwrap().to_be_bytes();
    let page = ScsDecoder::new(1399)
        .unwrap()
        .decode(&[14, 13, pair[0], pair[1], 15, 0xc1])
        .unwrap()
        .remove(0);
    assert_eq!(page.lines, ["𠀋 A"]);
    assert_eq!(page.raw.as_ref().unwrap()[0], [None, None, Some(193)]);
    assert_scalar_raw(&[page]);
}

#[test]
fn status_distinguishes_a_truncated_tail_without_losing_the_successful_prefix() {
    let incomplete: &[&[u8]] = &[
        &[0x03],
        &[0x03, 2, 0x40],
        &[0x35, 2, 0x40],
        &[0x34, 0xc0],
        &[0x28, 0x00],
        &[0x04],
        &[0x08],
        &[0x2b],
        &[0x2b, 0xfd],
        &[0x2b, 0xfd, 0x04, 0x03, 0x00],
    ];
    for tail in incomplete {
        let mut data = vec![0xc1, 0xc2, 0xc3];
        data.extend_from_slice(tail);
        let mut inspected = ScsDecoder::new(37).unwrap();
        let result = inspected.decode_with_status(&data).unwrap();
        assert!(result.truncated_tail, "unfinished {tail:02x?}");
        assert!(!format!("{result:?}").contains("ABC"));
        let mut ordinary = ScsDecoder::new(37).unwrap();
        assert_eq!(result.pages, ordinary.decode(&data).unwrap());
        assert_eq!(result.pages[0].lines[0], "ABC");
    }
    let mut inspected = ScsDecoder::new(939).unwrap();
    assert!(
        inspected
            .decode_with_status(&[0x0e, 0x42])
            .unwrap()
            .truncated_tail
    );
    for data in [&[][..], &[0xc1][..], &[0x0e, 0x42, 0x42, 0x0f][..]] {
        let result = inspected.decode_with_status(data).unwrap();
        assert!(!result.truncated_tail);
    }
}
