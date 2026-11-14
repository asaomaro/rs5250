use serde_json::Value;
use std::collections::BTreeMap;
use ts5250_scs::{
    model::{OverGlyph, RuleStyle, RuleWeight},
    *,
};
#[path = "support/report_values.rs"]
mod values;
use values::{array, field, name, number, units};
fn reading(value: Option<&Value>) -> Option<SbcsReading> {
    let value = value?;
    if value["kind"] == "undefined" {
        return None;
    }
    Some(match name(value).as_str() {
        "kana" => SbcsReading::Kana,
        "latin" => SbcsReading::Latin,
        _ => panic!("unexpected fixture reading"),
    })
}
fn raw(value: Option<&Value>) -> Option<Vec<Option<u8>>> {
    let value = value?;
    if value["kind"] == "undefined" {
        return None;
    }
    Some(
        array(value)
            .iter()
            .map(|v| {
                if v["kind"] == "undefined" {
                    None
                } else {
                    let n = number(v);
                    assert!(n.is_finite() && (0.0..=255.0).contains(&n) && n.fract() == 0.0);
                    Some(n as u8)
                }
            })
            .collect(),
    )
}
fn assert_text(actual: &[u16], expected: &Value) {
    assert_eq!(expected["kind"], "string");
    assert_eq!(actual, units(&expected["units"]));
}
fn assert_segments(actual: &[ReportSeg], expected: &Value) {
    let expected = array(expected);
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(&expected) {
        match actual {
            ReportSeg::Text { text, alt } => {
                assert_eq!(name(field(expected, "kind").unwrap()), "text");
                assert_text(text, field(expected, "text").unwrap());
                match (alt, field(expected, "alt")) {
                    (Some(actual), Some(expected)) => assert_text(actual, expected),
                    (None, None) => {}
                    _ => panic!("alternate property presence changed"),
                }
            }
            ReportSeg::Wide { text } => {
                assert_eq!(name(field(expected, "kind").unwrap()), "wide");
                assert_text(text, field(expected, "text").unwrap());
                assert!(field(expected, "alt").is_none());
            }
        }
    }
}
#[test]
fn every_typed_report_case_matches_original_without_losing_float_bits() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../contracts/scs/fixtures.json")).unwrap();
    let mut counts = BTreeMap::<String, usize>::new();
    let mut skipped = 0;
    let mut scale_bits_cases = 0;
    for case in fixture["report"]["cases"].as_array().unwrap() {
        if case["scope"] == "js_observation" {
            skipped += 1;
            continue;
        }
        assert_eq!(case["scope"], "original_replay");
        let args = array(&case["args"]);
        let expected = &case["outcome"]["ok"];
        assert!(!expected.is_null(), "{}", case["id"]);
        let function = case["function"].as_str().unwrap();
        match function {
            "displayableChar" => {
                assert_text(&displayable_char(&units(&args[0]["units"])), expected)
            }
            "reportLineSegs" => {
                let raw = raw(args.get(1));
                let segments = report_line_segs(
                    &units(&args[0]["units"]),
                    raw.as_deref().unwrap_or(&[]),
                    reading(args.get(2)),
                );
                assert_segments(&segments, expected);
            }
            "lineHasAlt" => {
                let raw = raw(args.get(1));
                assert_eq!(
                    line_has_alt(
                        &units(&args[0]["units"]),
                        raw.as_deref(),
                        reading(args.get(2)).unwrap()
                    ),
                    expected["value"].as_bool().unwrap()
                );
            }
            "overGlyphView" => {
                let object = &args[0];
                let raw = field(object, "raw").map(|v| u8::try_from(number(v) as u64).unwrap());
                let glyph = OverGlyph {
                    x: 0.0,
                    text: units(&field(object, "text").unwrap()["units"]),
                    scale: number(field(object, "scale").unwrap()),
                    raw,
                };
                let view = over_glyph_view(&glyph, reading(args.get(1)));
                assert_text(&view.text, field(expected, "text").unwrap());
                assert_eq!(
                    view.wide,
                    field(expected, "wide").unwrap()["value"].as_bool().unwrap()
                );
                assert_eq!(
                    view.scale.to_bits(),
                    number(field(expected, "scale").unwrap()).to_bits(),
                    "{}",
                    case["id"]
                );
                if case["id"]
                    .as_str()
                    .unwrap()
                    .starts_with("glyph-scale-bits:")
                {
                    scale_bits_cases += 1;
                }
            }
            "ruleLook" => {
                let rule = &args[0];
                let weight = match name(field(rule, "weight").unwrap()).as_str() {
                    "thin" => RuleWeight::Thin,
                    "bold" => RuleWeight::Bold,
                    "pair" => RuleWeight::Pair,
                    _ => panic!("unexpected fixture weight"),
                };
                let view = rule_look(&RuleStyle {
                    dotted: field(rule, "dotted").unwrap()["value"].as_bool().unwrap(),
                    weight,
                });
                assert_eq!(
                    f64::from(view.px).to_bits(),
                    number(field(expected, "px").unwrap()).to_bits()
                );
                assert_eq!(
                    view.pt.to_bits(),
                    number(field(expected, "pt").unwrap()).to_bits()
                );
                assert_eq!(
                    match view.style {
                        RuleLineStyle::Solid => "solid",
                        RuleLineStyle::Dotted => "dotted",
                        RuleLineStyle::Double => "double",
                    },
                    name(field(expected, "style").unwrap())
                );
            }
            _ => panic!("unexpected fixture function"),
        }
        *counts.entry(function.to_owned()).or_default() += 1;
    }
    assert_eq!(skipped, 38);
    assert_eq!(counts.values().sum::<usize>(), 691);
    assert_eq!(scale_bits_cases, 5);
    assert_eq!(
        counts,
        BTreeMap::from([
            ("displayableChar".into(), 17),
            ("reportLineSegs".into(), 567),
            ("lineHasAlt".into(), 34),
            ("overGlyphView".into(), 67),
            ("ruleLook".into(), 6)
        ])
    );
}
#[test]
fn optional_runs_first_scalar_and_lone_units_keep_their_distinct_meanings() {
    assert_eq!(displayable_char(&[65, 0xd800]), [65, 0xd800]);
    assert_eq!(displayable_char(&[0, 65]), [32]);
    let glyph = OverGlyph {
        x: 0.0,
        text: vec![0x6f22, 0xd800],
        scale: f64::from_bits(0x7ff8000000000052),
        raw: Some(129),
    };
    let view = over_glyph_view(&glyph, Some(SbcsReading::Kana));
    assert!(view.wide);
    assert_eq!(view.text, glyph.text);
    assert_eq!(view.scale.to_bits(), glyph.scale.to_bits());
    assert_eq!(
        report_line_segs(&[0xd800, 65, 0xdc00], &[], None),
        [ReportSeg::Text {
            text: vec![0xd800, 65, 0xdc00],
            alt: None
        }]
    );
    assert_eq!(
        report_line_segs(
            &[97, 0x65e5, 98],
            &[Some(129), None, None, Some(130)],
            Some(SbcsReading::Kana)
        ),
        [
            ReportSeg::Text {
                text: vec![97],
                alt: Some(vec![0xff71])
            },
            ReportSeg::Wide { text: vec![0x65e5] },
            ReportSeg::Text {
                text: vec![98],
                alt: Some(vec![0xff72])
            },
        ]
    );
    assert!(!line_has_alt(&[97], None, SbcsReading::Kana));
    assert!(!line_has_alt(&[97], Some(&[]), SbcsReading::Kana));
    assert!(line_has_alt(&[97], Some(&[Some(129)]), SbcsReading::Kana));
}
