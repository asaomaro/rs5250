use serde_json::Value;
use ts5250_scs::{model::*, *};
#[path = "report_values.rs"]
mod tagged;
pub use tagged::{array, field, name, number, units};
fn optional(value: Option<&Value>) -> Option<&Value> {
    value.filter(|v| v["kind"] != "undefined")
}
fn text(value: Option<&Value>) -> Option<Vec<u16>> {
    optional(value).map(|v| units(&v["units"]))
}
fn reading(value: &Value) -> SbcsReading {
    match name(value).as_str() {
        "kana" => SbcsReading::Kana,
        "latin" => SbcsReading::Latin,
        _ => panic!("unexpected reading"),
    }
}
fn weight(value: &Value) -> RuleWeight {
    match name(value).as_str() {
        "thin" => RuleWeight::Thin,
        "bold" => RuleWeight::Bold,
        "pair" => RuleWeight::Pair,
        _ => panic!("unexpected weight"),
    }
}
fn rule(value: &Value) -> RuleStyle {
    RuleStyle {
        dotted: field(value, "dotted").unwrap()["value"].as_bool().unwrap(),
        weight: weight(field(value, "weight").unwrap()),
    }
}
fn uint(value: &Value) -> u32 {
    let n = number(value);
    assert!((0.0..=u32::MAX as f64).contains(&n) && n.fract() == 0.0);
    n as u32
}
/// 原版のtyped legacy入力をraw UTF16のまま公開modelへ戻す。
pub fn pages(input: &Value) -> Vec<LogicalPage> {
    array(input)
        .iter()
        .map(|v| LogicalPage {
            rows: uint(field(v, "rows").unwrap()),
            cols: uint(field(v, "cols").unwrap()),
            lines: array(field(v, "lines").unwrap())
                .iter()
                .map(|s| units(&s["units"]))
                .collect(),
            raw: optional(field(v, "raw")).map(|r| {
                array(r)
                    .iter()
                    .map(|r| {
                        array(r)
                            .iter()
                            .map(|v| {
                                if v["kind"] == "undefined" {
                                    None
                                } else {
                                    Some(uint(v) as u8)
                                }
                            })
                            .collect()
                    })
                    .collect()
            }),
            shifts: optional(field(v, "shifts")).map(|r| {
                array(r)
                    .iter()
                    .map(|r| {
                        array(r)
                            .iter()
                            .map(|m| ShiftMark {
                                col: number(field(m, "col").unwrap()),
                                width: uint(field(m, "width").unwrap()) as u8,
                                kind: match name(field(m, "kind").unwrap()).as_str() {
                                    "so" => ShiftKind::So,
                                    "si" => ShiftKind::Si,
                                    _ => panic!("unexpected shift"),
                                },
                            })
                            .collect()
                    })
                    .collect()
            }),
            decor: optional(field(v, "decor")).map(|r| {
                array(r)
                    .iter()
                    .map(|d| {
                        if d["kind"] == "undefined" {
                            None
                        } else {
                            Some(RowDecor {
                                glyphs: optional(field(d, "glyphs")).map(|gs| {
                                    array(gs)
                                        .iter()
                                        .map(|g| OverGlyph {
                                            x: number(field(g, "x").unwrap()),
                                            text: units(&field(g, "text").unwrap()["units"]),
                                            scale: number(field(g, "scale").unwrap()),
                                            raw: optional(field(g, "raw")).map(|r| uint(r) as u8),
                                        })
                                        .collect()
                                }),
                                h: optional(field(d, "h")).map(|hs| {
                                    array(hs)
                                        .iter()
                                        .map(|h| HRule {
                                            x1: number(field(h, "x1").unwrap()),
                                            x2: number(field(h, "x2").unwrap()),
                                            style: rule(h),
                                        })
                                        .collect()
                                }),
                                v: optional(field(d, "v")).map(|vs| {
                                    array(vs)
                                        .iter()
                                        .map(|v| VRule {
                                            x: number(field(v, "x").unwrap()),
                                            style: rule(v),
                                        })
                                        .collect()
                                }),
                            })
                        }
                    })
                    .collect()
            }),
            paint: None,
        })
        .collect()
}
pub fn meta(input: &Value) -> SpoolHtmlMeta {
    SpoolHtmlMeta {
        captured_at: text(field(input, "capturedAt")),
        session_id: text(field(input, "sessionId")),
        host: text(field(input, "host")),
        spool_id: text(field(input, "spoolId")),
        title: text(field(input, "title")),
        note: text(field(input, "note")),
    }
}
pub fn style(input: &Value) -> SpoolHtmlStyle {
    SpoolHtmlStyle {
        shift_marks: optional(field(input, "shiftMarks")).map(|v| match name(v).as_str() {
            "none" => ShiftMarkView::None,
            "dim" => ShiftMarkView::Dim,
            "strong" => ShiftMarkView::Strong,
            _ => panic!("unexpected markview"),
        }),
        sbcs: optional(field(input, "sbcs")).map(|v| SpoolSbcsToggle {
            host: reading(field(v, "host").unwrap()),
            initial: optional(field(v, "initial")).map(reading),
        }),
        font: text(field(input, "font")),
    }
}
