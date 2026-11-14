//! 原版session/terminal-type.tsの申告語彙。codecの対応可否とは別の集合を保持する。
//! 動的printer表は20261114-native-tn5250-wire D18の予算を確保前に検査する。
use crate::{Resource, UserVar, Utf16, WireError, WireLimits};
use std::fmt;

/// ホストへ申告する表示寸法。描画bufferや画面命令はこの層へ持ち込まない。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenSize {
    Size24x80,
    Size27x132,
}
/// 端末申告用のDBCS集合。pure DBCS codecの可否から推測しない。
pub const fn is_dbcs_ccsid(ccsid: u32) -> bool {
    matches!(ccsid, 930 | 939 | 1399 | 931 | 5035 | 5026)
}
/// CCSIDと寸法に応じた表示端末の型番を返す。
pub const fn terminal_type_for(ccsid: u32, size: ScreenSize) -> &'static str {
    if is_dbcs_ccsid(ccsid) {
        "IBM-5555-C01"
    } else {
        match size {
            ScreenSize::Size24x80 => "IBM-3179-2",
            ScreenSize::Size27x132 => "IBM-3477-FC",
        }
    }
}
/// HPTの有無を明示してプリンター型番を選ぶ。
pub const fn printer_terminal_type_for(ccsid: u32, hpt: bool) -> &'static str {
    if is_dbcs_ccsid(ccsid) && !hpt {
        "IBM-5553-B01"
    } else {
        "IBM-3812-1"
    }
}
/// DEVNAMEや認証を含まない、順序付きプリンター申告。
#[derive(Clone, PartialEq, Eq)]
pub struct PrinterDeclaration {
    pub terminal_type: &'static str,
    pub user_vars: Vec<UserVar>,
}
impl fmt::Debug for PrinterDeclaration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrinterDeclaration")
            .field("terminal_type", &self.terminal_type)
            .field("user_variables", &self.user_vars.len())
            .finish()
    }
}
#[derive(Clone, Copy)]
enum Value<'a> {
    Missing,
    Text(&'a str),
    Model(&'a [u16]),
    Raw(&'a [u8]),
}
/// 生成前の借用descriptorで集計し、動的modelをcloneしてから拒否しない。
fn specifications<'a>(
    ccsid: u32,
    model: Option<&'a [u16]>,
) -> impl Clone + Iterator<Item = (&'static str, Value<'a>)> {
    let dbcs = is_dbcs_ccsid(ccsid);
    let hpt = model.is_some();
    [
        Some(("IBMMSGQNAME", Value::Text("QSYSOPR"))),
        Some(("IBMMSGQLIB", Value::Text("*LIBL"))),
        (!dbcs || hpt).then_some(("IBMFONT", Value::Text("11"))),
        (!hpt).then_some(("IBMFORMFEED", Value::Missing)),
        (!dbcs || hpt).then_some(("IBMBUFFERSIZE", Value::Text("768"))),
        (dbcs && !hpt).then_some(("IBMIGCFEAT", Value::Text("2424J0"))),
        Some(("IBMTRANSFORM", Value::Text(if hpt { "1" } else { "0" }))),
        model.map(|value| ("IBMMFRTYPMDL", Value::Model(value))),
        hpt.then_some(("IBMPPRSRC1", Value::Raw(&[2, 0]))),
        hpt.then_some(("IBMPPRSRC2", Value::Raw(&[2, 0]))),
        hpt.then_some(("IBMENVELOPE", Value::Raw(&[2, 0]))),
        (hpt && !dbcs).then_some(("IBMASCII899", Value::Text("0"))),
        hpt.then_some(("IBMWSCSTNAME", Value::Text("*NONE"))),
    ]
    .into_iter()
    .flatten()
}
/// Some(empty)もHPTあり。入力全体と生成表の保持量を先行検査してから所有値を作る。
pub fn printer_declaration(
    ccsid: u32,
    transform_to: Option<&[u16]>,
    limits: &WireLimits,
) -> Result<PrinterDeclaration, WireError> {
    if let Some(model) = transform_to {
        limits.check(Resource::ConfigTextUnits, model.len())?;
    }
    let model = transform_to.map(|value| {
        &value[..value
            .iter()
            .position(|unit| *unit == 95)
            .unwrap_or(value.len())]
    });
    let terminal_type = printer_terminal_type_for(ccsid, model.is_some());
    let specs = specifications(ccsid, model);
    limits.check(Resource::UserVariables, specs.clone().count())?;
    let mut text = terminal_type.len();
    let mut raw = 0;
    limits.check(Resource::ConfigTextUnits, text)?;
    for (name, value) in specs.clone() {
        text = limits.checked_add(Resource::ConfigTextUnits, text, name.len())?;
        match value {
            Value::Text(value) => {
                text = limits.checked_add(Resource::ConfigTextUnits, text, value.len())?
            }
            Value::Model(value) => {
                text = limits.checked_add(Resource::ConfigTextUnits, text, value.len())?
            }
            Value::Raw(value) => {
                raw = limits.checked_add(Resource::ConfigRawBytes, raw, value.len())?
            }
            Value::Missing => {}
        }
    }
    let user_vars = specs
        .map(|(name, value)| {
            let (value, raw) = match value {
                Value::Missing => (None, None),
                Value::Text(value) => (Some(value.encode_utf16().collect::<Utf16>()), None),
                Value::Model(value) => (Some(value.to_vec()), None),
                Value::Raw(value) => (None, Some(value.to_vec())),
            };
            UserVar {
                name: name.encode_utf16().collect(),
                value,
                raw,
            }
        })
        .collect();
    Ok(PrinterDeclaration {
        terminal_type,
        user_vars,
    })
}
