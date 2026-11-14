use serde_json::{Value, json};
use ts5250_scs::model::*;
/// 契約/example共通の値投影。optional欠落をnullや空配列へ修復しない。
pub fn page(page: &LogicalPage, paint: bool) -> Value {
    let mut value = json!({"rows":page.rows,"cols":page.cols,"lines":page.lines});
    if let Some(raw) = &page.raw {
        value["raw"] = json!(raw);
    }
    if let Some(shifts) = &page.shifts {
        value["shifts"]=json!(shifts.iter().map(|r|r.iter().map(|m|json!({"col":m.col,"width":m.width,"kind":match m.kind{ShiftKind::So=>"so",ShiftKind::Si=>"si"}})).collect::<Vec<_>>()).collect::<Vec<_>>());
    }
    if let Some(decor) = &page.decor {
        value["decor"]=json!(decor.iter().map(|row|row.as_ref().map(|r|{
        let mut v=json!({});
        if let Some(gs)=&r.glyphs{v["glyphs"]=json!(gs.iter().map(|g|{let mut v=json!({"x":g.x,"text":g.text,"scale":g.scale});if let Some(raw)=g.raw{v["raw"]=json!(raw);}v}).collect::<Vec<_>>());}
        if let Some(h)=&r.h{v["h"]=json!(h.iter().map(|r|json!({"x1":r.x1,"x2":r.x2,"dotted":r.style.dotted,"weight":weight(r.style.weight)})).collect::<Vec<_>>());}
        if let Some(vr)=&r.v{v["v"]=json!(vr.iter().map(|r|json!({"x":r.x,"dotted":r.style.dotted,"weight":weight(r.style.weight)})).collect::<Vec<_>>());}v
    })).collect::<Vec<_>>());
    }
    if paint && let Some(rows) = &page.paint {
        value["paint"]=json!(rows.iter().map(|r|r.as_ref().map(|r|json!({"glyphs":r.glyphs.iter().map(|g|{
        let mut v=json!({"x":g.x,"text":g.text,"columns":g.columns.as_u8(),"scale_x":g.scale_x.as_f64(),"scale_y":g.scale_y.as_f64(),"origin":match g.origin{VerticalOrigin::Baseline=>"baseline",VerticalOrigin::FontTop=>"font_top"}});if let Some(raw)=g.raw{v["raw"]=json!(raw);}v
    }).collect::<Vec<_>>()}))).collect::<Vec<_>>());
    }
    value
}
fn weight(weight: RuleWeight) -> &'static str {
    match weight {
        RuleWeight::Thin => "thin",
        RuleWeight::Bold => "bold",
        RuleWeight::Pair => "pair",
    }
}
