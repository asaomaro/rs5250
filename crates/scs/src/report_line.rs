//! Native semantic本文とSBCS読み。物理columnをUTF8 byte indexとして使わない。
use crate::model::{RuleStyle, RuleWeight};
use ts5250_ebcdic::katakana::{katakana_char, latin_char};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SbcsReading {
    Kana,
    Latin,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportSeg {
    Text { text: String, alt: Option<String> },
    Wide { text: String },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleLineStyle {
    Solid,
    Dotted,
    Double,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleLook {
    pub px: u8,
    pub style: RuleLineStyle,
}

/// 制御字/未定義字の印字を空白にし、表示へ制御を漏らさない。
pub fn displayable_char(ch: char) -> char {
    if ch.is_control() || ch == '\u{fffd}' {
        ' '
    } else {
        ch
    }
}
/// 幅は共通文字表から調べる。印字履歴ではこの推測でなくstream columnsを使う。
pub(crate) fn wide(ch: char) -> bool {
    let mut utf8 = [0; 4];
    ts5250_base::width::is_full_width(ch.encode_utf8(&mut utf8))
}
/// 保存raw byteだけを読み替え、字形を再度可視化する。
pub(crate) fn recode(byte: u8, reading: SbcsReading) -> char {
    displayable_char(
        char::from_u32(u32::from(match reading {
            SbcsReading::Kana => katakana_char(byte),
            SbcsReading::Latin => latin_char(byte),
        }))
        .expect("built-in SBCS table contains scalar"),
    )
}
/// 共通walkerは生成せず1字ずつ通知するため、rendererが先に全出力量を計数できる。
pub(crate) fn characters<'a>(
    line: &'a str,
    raw: &'a [Option<u8>],
    alt: Option<SbcsReading>,
) -> impl Iterator<Item = (char, Option<char>, bool)> + 'a {
    line.chars().enumerate().map(move |(ordinal, ch)| {
        let ch = displayable_char(ch);
        let raw_byte = raw.get(ordinal).copied().flatten();
        let is_wide = raw_byte.is_none() && wide(ch);
        let alternate = raw_byte
            .zip(alt)
            .map(|(byte, reading)| recode(byte, reading))
            .filter(|other| *other != ch);
        (ch, alternate, is_wide)
    })
}
/// 同じ読みにまとまる本文runとwideセルを返す。
pub fn report_line_segs(
    line: &str,
    raw: &[Option<u8>],
    alt: Option<SbcsReading>,
) -> Vec<ReportSeg> {
    let mut output = Vec::new();
    for (ch, alternate, is_wide) in characters(line, raw, alt) {
        if is_wide {
            output.push(ReportSeg::Wide {
                text: ch.to_string(),
            });
            continue;
        }
        let different = alternate.is_some();
        if let Some(ReportSeg::Text { text, alt }) = output
            .last_mut()
            .filter(|seg| matches!(seg,ReportSeg::Text{alt,..} if alt.is_some()==different))
        {
            text.push(ch);
            if let Some(alt) = alt {
                alt.push(alternate.unwrap());
            }
        } else {
            output.push(ReportSeg::Text {
                text: ch.to_string(),
                alt: alternate.map(|ch| ch.to_string()),
            });
        }
    }
    output
}
/// rawが無い行は読替えなし。
pub fn line_has_alt(line: &str, raw: Option<&[Option<u8>]>, alt: SbcsReading) -> bool {
    characters(line, raw.unwrap_or(&[]), Some(alt)).any(|(_, alt, _)| alt.is_some())
}
/// SCS罫線の太さと閉じたCSS線種を返す。
pub fn rule_look(rule: &RuleStyle) -> RuleLook {
    RuleLook {
        px: match rule.weight {
            RuleWeight::Thin => 1,
            RuleWeight::Bold => 2,
            RuleWeight::Pair => 3,
        },
        style: if rule.dotted {
            RuleLineStyle::Dotted
        } else if rule.weight == RuleWeight::Pair {
            RuleLineStyle::Double
        } else {
            RuleLineStyle::Solid
        },
    }
}
