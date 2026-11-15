//! Explicit native verification JSON; no old shape, tags, unit arrays, or migration reader.
use serde_json::{Value, json};
use ts5250_scs::model::*;
/// Preserve String/char as JSON Unicode text and physical raw/columns as numeric metadata.
pub fn page(page: &LogicalPage) -> Value {
    json!({"rows":page.rows,"cols":page.cols,"lines":page.lines,"raw":page.raw,
        "shifts":page.shifts.as_ref().map(|rows|rows.iter().map(|row|row.iter().map(|m|json!({"col":m.col,"width":m.width,"kind":match m.kind{ShiftKind::So=>"so",ShiftKind::Si=>"si"}})).collect::<Vec<_>>()).collect::<Vec<_>>()),
        "decor":page.decor.as_ref().map(|rows|rows.iter().map(|r|r.as_ref().map(|r|json!({"h":r.h.as_ref().map(|v|v.iter().map(|h|json!({"x1":h.x1,"x2":h.x2,"dotted":h.style.dotted,"weight":weight(h.style.weight)})).collect::<Vec<_>>()),"v":r.v.as_ref().map(|v|v.iter().map(|v|json!({"x":v.x,"dotted":v.style.dotted,"weight":weight(v.style.weight)})).collect::<Vec<_>>())}))).collect::<Vec<_>>()),
        "paint":page.paint.as_ref().map(|rows|rows.iter().map(|r|r.as_ref().map(|r|json!({"glyphs":r.glyphs.iter().map(|g|json!({"x":g.x,"text":g.text,"raw":g.raw,"columns":g.columns.as_u8(),"scale_x":g.scale_x.as_f64(),"scale_y":g.scale_y.as_f64(),"origin":match g.origin{VerticalOrigin::Baseline=>"baseline",VerticalOrigin::FontTop=>"font_top"}})).collect::<Vec<_>>()}))).collect::<Vec<_>>())})
}
fn weight(weight: RuleWeight) -> &'static str {
    match weight {
        RuleWeight::Thin => "thin",
        RuleWeight::Bold => "bold",
        RuleWeight::Pair => "pair",
    }
}
