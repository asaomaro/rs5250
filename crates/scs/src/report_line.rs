//! 参照: 原版packages/scs/src/report-line.tsの5公開関数。
//! 本文とlegacy glyphはUnicode表示幅、paintは印字時columnsで桁を決める（20261114-native-scs D11）。
use crate::model::{GlyphColumns, OverGlyph, PaintGlyph, RuleStyle, RuleWeight};
use crate::text::{code_point, code_points};
use ts5250_ebcdic::katakana::{katakana_char, latin_char};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SbcsReading {
    Kana,
    Latin,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportSeg {
    Text {
        text: Vec<u16>,
        alt: Option<Vec<u16>>,
    },
    Wide {
        text: Vec<u16>,
    },
}
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphView {
    pub text: Vec<u16>,
    pub wide: bool,
    pub scale: f64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleLineStyle {
    Solid,
    Dotted,
    Double,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RuleLook {
    pub px: u8,
    pub style: RuleLineStyle,
    pub pt: f64,
}

/// 原版と同じく先頭codepointだけを検査する。その他のunitや孤立surrogateは修復しない。
pub fn displayable_char(input: &[u16]) -> Vec<u16> {
    displayable_slice(input).to_vec()
}
/// 判定/rendererは可視化を借用し、巨大glyphのtextを一時cloneしない。
pub(crate) fn displayable_slice(input: &[u16]) -> &[u16] {
    match code_point(input) {
        None | Some(0..=0x1f | 0x7f..=0x9f | 0xfffd) => &[32],
        _ => input,
    }
}

/// 幅の所有元へ先頭scalarだけを渡す。後続の孤立unitで先頭の幅を変えない。
pub(crate) fn wide(input: &[u16]) -> bool {
    code_point(input)
        .and_then(char::from_u32)
        .is_some_and(|ch| {
            let mut utf8 = [0; 4];
            ts5250_base::width::is_full_width(ch.encode_utf8(&mut utf8))
        })
}
/// 同じ可視化を全ての読み直しへ適用し、未定義字や制御字を描画へ漏らさない。
pub(crate) fn recode(byte: u8, reading: SbcsReading) -> Vec<u16> {
    displayable_char(&[match reading {
        SbcsReading::Kana => katakana_char(byte),
        SbcsReading::Latin => latin_char(byte),
    }])
}
/// legacyとpaintの読み処理を共通化し、幅の判定元だけを明示的に変える。
fn glyph_text(
    input: &[u16],
    raw: Option<u8>,
    alt: Option<SbcsReading>,
    columns: Option<GlyphColumns>,
) -> (Vec<u16>, bool) {
    let text = displayable_char(input);
    let wide = columns.map_or_else(|| wide(&text), |c| c == GlyphColumns::Dbcs2);
    let shown = match (wide, raw, alt) {
        (false, Some(byte), Some(reading)) => recode(byte, reading),
        _ => text,
    };
    (shown, wide)
}
/// 行のUTF16をJS for-of単位で区切り、読みが変わる区間だけalternate本文を持たせる。
pub fn report_line_segs(
    line: &[u16],
    raw: &[Option<u8>],
    alt: Option<SbcsReading>,
) -> Vec<ReportSeg> {
    let mut output = vec![];
    let mut run = vec![];
    let mut run_alt = vec![];
    let mut different = false;
    let mut col = 0;
    for point in code_points(line) {
        let ch = displayable_char(point);
        if wide(&ch) {
            flush(&mut output, &mut run, &mut run_alt, different);
            output.push(ReportSeg::Wide { text: ch });
            col += 2;
            continue;
        }
        let alternate = match (raw.get(col).copied().flatten(), alt) {
            (Some(byte), Some(reading)) => recode(byte, reading),
            _ => ch.clone(),
        };
        let diff = alternate != ch;
        if diff != different {
            flush(&mut output, &mut run, &mut run_alt, different);
            different = diff;
        }
        run.extend(ch);
        run_alt.extend(alternate);
        col += 1;
    }
    flush(&mut output, &mut run, &mut run_alt, different);
    output
}
/// wide境界でrunだけを閉じる。diff状態は原版どおり次の半角区間へ残す。
fn flush(
    output: &mut Vec<ReportSeg>,
    run: &mut Vec<u16>,
    alternate: &mut Vec<u16>,
    different: bool,
) {
    if run.is_empty() {
        return;
    }
    output.push(ReportSeg::Text {
        text: std::mem::take(run),
        alt: if different {
            Some(std::mem::take(alternate))
        } else {
            alternate.clear();
            None
        },
    });
}
/// legacy glyphは元の可視字の幅で読み替えを判断し、scaleの全IEEE754 bitsをそのまま返す。
pub fn over_glyph_view(glyph: &OverGlyph, alt: Option<SbcsReading>) -> GlyphView {
    let (text, wide) = glyph_text(&glyph.text, glyph.raw, alt, None);
    GlyphView {
        text,
        wide,
        scale: glyph.scale,
    }
}
/// 印字時のcolumnsを使ってpaintを読み直す。Unicode幅からSBCS/DBCSを推測しない。
pub(crate) fn paint_glyph_view(glyph: &PaintGlyph, alt: Option<SbcsReading>) -> GlyphView {
    let (text, wide) = glyph_text(&glyph.text, glyph.raw, alt, Some(glyph.columns));
    GlyphView {
        text,
        wide,
        scale: glyph.scale_x.as_f64(),
    }
}
/// 罫線の太さとCSS styleを返す。二重かつ点線は原版と同じdottedを優先する。
pub fn rule_look(rule: &RuleStyle) -> RuleLook {
    let pt = if rule.weight == RuleWeight::Bold {
        1.5
    } else {
        0.75
    };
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
        pt,
    }
}
/// rawが無い行は読み替えなし。altは原版TS署名どおり必須（undefined呼出しはparent:T13）。
pub fn line_has_alt(line: &[u16], raw: Option<&[Option<u8>]>, alt: SbcsReading) -> bool {
    let Some(raw) = raw else {
        return false;
    };
    let mut col = 0;
    for point in code_points(line) {
        let ch = displayable_char(point);
        if wide(&ch) {
            col += 2;
            continue;
        }
        if raw
            .get(col)
            .copied()
            .flatten()
            .is_some_and(|byte| recode(byte, alt) != ch)
        {
            return true;
        }
        col += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FontScale, VerticalOrigin};
    #[test]
    fn paint_reads_stream_columns_while_legacy_reads_unicode_width() {
        let text = "漢".encode_utf16().collect::<Vec<_>>();
        let legacy = OverGlyph {
            x: 0.0,
            text: text.clone(),
            scale: 0.5,
            raw: Some(129),
        };
        assert_eq!(over_glyph_view(&legacy, Some(SbcsReading::Kana)).text, text);
        let mut paint = PaintGlyph {
            x: 0.0,
            text,
            raw: Some(129),
            columns: GlyphColumns::Sbcs1,
            scale_x: FontScale::Half,
            scale_y: FontScale::Normal,
            origin: VerticalOrigin::Baseline,
        };
        let view = paint_glyph_view(&paint, Some(SbcsReading::Kana));
        assert_eq!(view.text, [0xff71]);
        assert!(!view.wide);
        assert_eq!(view.scale, 0.5);
        assert_eq!(paint.columns, GlyphColumns::Sbcs1);
        paint.text = vec![65];
        paint.raw = None;
        paint.columns = GlyphColumns::Dbcs2;
        let view = paint_glyph_view(&paint, Some(SbcsReading::Kana));
        assert_eq!(view.text, [65]);
        assert!(view.wide);
        assert_eq!(paint.columns, GlyphColumns::Dbcs2);
    }
}
