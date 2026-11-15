//! Native Unicode text, physical-column reading and rule appearance.
use ts5250_scs::{model::*, *};
#[test]
fn unicode_segments_use_scalar_raw_instead_of_utf8_or_column_offsets() {
    let segments = report_line_segs(
        "a機b𠀋",
        &[Some(129), None, Some(130), None],
        Some(SbcsReading::Kana),
    );
    assert_eq!(
        segments,
        vec![
            ReportSeg::Text {
                text: "a".into(),
                alt: Some("ｱ".into())
            },
            ReportSeg::Wide { text: "機".into() },
            ReportSeg::Text {
                text: "b".into(),
                alt: Some("ｲ".into())
            },
            ReportSeg::Text {
                text: "𠀋".into(),
                alt: None
            }
        ]
    );
    assert!(line_has_alt(
        "a機b",
        Some(&[Some(129), None, Some(130), None]),
        SbcsReading::Kana
    ));
    assert!(line_has_alt("機", Some(&[Some(129)]), SbcsReading::Kana));
    assert!(!line_has_alt("機", Some(&[None]), SbcsReading::Kana));
    assert!(!line_has_alt("a", None, SbcsReading::Kana));
    assert_eq!(report_line_segs("", &[], None), vec![]);
    assert_eq!(
        report_line_segs("ab", &[], None),
        vec![ReportSeg::Text {
            text: "ab".into(),
            alt: None
        }]
    );
}
#[test]
fn controls_and_rule_styles_have_explicit_native_results() {
    for ch in ['\0', '\u{1f}', '\u{7f}', '\u{85}', '\u{fffd}'] {
        assert_eq!(displayable_char(ch), ' ');
    }
    assert_eq!(displayable_char('𠀋'), '𠀋');
    for (weight, px, solid) in [
        (RuleWeight::Thin, 1, RuleLineStyle::Solid),
        (RuleWeight::Bold, 2, RuleLineStyle::Solid),
        (RuleWeight::Pair, 3, RuleLineStyle::Double),
    ] {
        assert_eq!(
            rule_look(&RuleStyle {
                dotted: false,
                weight
            }),
            RuleLook { px, style: solid }
        );
        assert_eq!(
            rule_look(&RuleStyle {
                dotted: true,
                weight
            }),
            RuleLook {
                px,
                style: RuleLineStyle::Dotted
            }
        );
    }
}
