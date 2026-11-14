//! 参照: 原版packages/scs/src/scs.ts::decode/skip2b。
//! 本文gridと順序付き印字履歴を同じ入口で更新する（20261114-native-scs D3/D14）。
use crate::budget::Budget;
use crate::model::*;
use std::collections::BTreeSet;
use std::sync::Arc;
use ts5250_ebcdic::{Codec, codec_for_ccsid};

pub type WarningSink = dyn Fn(&str) + Send + Sync;
const MAX: usize = 32767;

pub struct ScsDecoder {
    codec: Codec,
    pair: Option<Codec>,
    spcc: i16,
    limits: ScsLimits,
    warning: Option<Arc<WarningSink>>,
}
impl ScsDecoder {
    /// 1インスタンスは印刷セッション相当。SPCCだけがjobを越えて残る。
    pub fn new(ccsid: u32) -> Result<Self, ScsError> {
        Self::with_limits(ccsid, ScsLimits::default())
    }
    /// 利用側が資源予算を指定してdecoderを作る。
    pub fn with_limits(ccsid: u32, limits: ScsLimits) -> Result<Self, ScsError> {
        let codec = codec_for_ccsid(ccsid)?;
        let pair = if ccsid == 290 {
            Some(codec_for_ccsid(930)?)
        } else if codec.is_dbcs() {
            Some(codec)
        } else {
            None
        };
        Ok(Self {
            codec,
            pair,
            spcc: 1,
            limits,
            warning: None,
        })
    }
    /// 無出力を既定とする。callbackのpanicは利用側へそのまま返す。
    pub fn set_warning_sink(&mut self, sink: Option<Arc<WarningSink>>) {
        self.warning = sink;
    }
    /// 全jobを一括復号する。chunkの結合とjob境界は呼出側が所有する。
    pub fn decode(&mut self, input: &[u8]) -> Result<Vec<LogicalPage>, ScsError> {
        self.start_job(input.len())?.run(input)
    }
    /// jobだけが予算/一時状態を所有する。新jobの作成でSPCC以外を必ず初期化する。
    fn start_job(&mut self, input_length: usize) -> Result<Job<'_>, ScsError> {
        let mut budget = Budget::new(self.limits);
        budget.charge(Resource::InputBytes, input_length)?;
        Ok(Job {
            codec: self.codec,
            pair: self.pair,
            spcc: &mut self.spcc,
            warning: self.warning.clone(),
            budget,
            rows: vec![],
            pages: vec![],
            row: 1,
            col: 1.0,
            max_row: 0,
            max_col: 0,
            scale_x: FontScale::Normal,
            scale_y: FontScale::Normal,
            dbcs: false,
            char_width: 7.2,
            vertical: vec![],
            vertical_positions: BTreeSet::new(),
            v_start: 0,
            can_clear: false,
        })
    }
}
#[derive(Default)]
struct Row {
    grid: Vec<Option<Vec<u16>>>,
    raw: Vec<Option<u8>>,
    shifts: Vec<ShiftMark>,
    decor: Option<RowDecor>,
    history: Vec<PaintGlyph>,
    paint: bool,
    right: f64,
}
struct Job<'a> {
    codec: Codec,
    pair: Option<Codec>,
    spcc: &'a mut i16,
    warning: Option<Arc<WarningSink>>,
    budget: Budget,
    rows: Vec<Row>,
    pages: Vec<LogicalPage>,
    row: u64,
    col: f64,
    max_row: usize,
    max_col: usize,
    scale_x: FontScale,
    scale_y: FontScale,
    dbcs: bool,
    char_width: f64,
    vertical: Vec<(i16, RuleStyle)>,
    vertical_positions: BTreeSet<i16>,
    v_start: u64,
    can_clear: bool,
}
/// codecのscalarを完全なUTF16へ写す。補助文字を単unitへ切り詰めない。
fn units(cp: u32) -> Vec<u16> {
    let mut buf = [0; 2];
    char::from_u32(cp)
        .expect("codec returns Unicode code point")
        .encode_utf16(&mut buf)
        .to_vec()
}
/// SCSの2byte値を符号付きとして解釈し、負の位置/設定を保持する。
fn signed(hi: u8, lo: u8) -> i16 {
    i16::from_be_bytes([hi, lo])
}
/// SFSSの既知倍率以外は通常倍率とする。
fn scale(byte: u8) -> FontScale {
    match byte {
        8 => FontScale::Half,
        32 => FontScale::Double,
        _ => FontScale::Normal,
    }
}
/// DGLの有効な6種類だけを受け、未知の種類は命令ごと無視できるようにする。
fn style(byte: u8) -> Option<RuleStyle> {
    Some(RuleStyle {
        dotted: byte & 8 != 0,
        weight: match byte {
            0 | 8 => RuleWeight::Thin,
            1 | 9 => RuleWeight::Bold,
            2 | 10 => RuleWeight::Pair,
            _ => return None,
        },
    })
}
/// SCDの距離を原版の段階表へ写し、罫線座標の除数を揃える。
fn char_width(distance: i16) -> f64 {
    match distance {
        ..=10 | 255 => 7.2,
        11..=12 => 6.0,
        13 => 5.3999999999999995,
        14..=15 => 4.8,
        16..=20 => 3.6,
        _ => 4.235294117647059,
    }
}
/// gridの継続cellを増字せず、未指定cellだけ半角空白にする。
fn line_units(grid: &[Option<Vec<u16>>]) -> impl Iterator<Item = u16> + '_ {
    grid.iter()
        .flat_map(|cell| cell.as_deref().unwrap_or(&[32]).iter().copied())
}
/// JS trim後の長さを確保前に求め、落とす末尾空白へ出力予算を課さない。
fn line_len(grid: &[Option<Vec<u16>>]) -> usize {
    line_units(grid)
        .enumerate()
        .filter(|(_, u)| {
            !char::from_u32(u32::from(*u)).is_some_and(ts5250_base::whitespace::is_js_whitespace)
        })
        .map(|(i, _)| i + 1)
        .last()
        .unwrap_or(0)
}
impl Job<'_> {
    /// 行の変更だけが縦線flushを可能にする。CRや同じ行へのPPでは立てない。
    fn move_row(&mut self, row: u64) {
        if row != self.row {
            self.can_clear = true;
        }
        self.row = row;
    }
    /// 疎な遠方行もstorage予算と固定上限の両方で確保前に検査する。
    fn ensure_row(&self, row: usize) -> Result<(), ScsError> {
        if row > MAX {
            return Err(ScsError::LimitExceeded {
                resource: Resource::RowSlots,
                limit: MAX,
            });
        }
        self.budget
            .ensure(Resource::RowSlots, row.saturating_sub(self.rows.len()))
    }
    /// 並走する本文/raw/mark/historyの行extentを一つの所有構造へ確保する。
    fn row_slot(&mut self, row: usize) -> Result<(), ScsError> {
        self.ensure_row(row)?;
        if row > self.rows.len() {
            self.budget
                .charge(Resource::RowSlots, row - self.rows.len())?;
            self.rows.resize_with(row, Row::default);
        }
        Ok(())
    }
    /// 空のRowDecor自身も資源なので、rule/glyphとは別に課金する。
    fn decor(&mut self, row: usize) -> Result<&mut RowDecor, ScsError> {
        self.ensure_row(row)?;
        let new = self.rows.get(row - 1).is_none_or(|r| r.decor.is_none());
        self.budget
            .ensure(Resource::DecorRecords, usize::from(new))?;
        self.row_slot(row)?;
        if new {
            self.budget.charge(Resource::DecorRecords, 1)?;
            self.rows[row - 1].decor = Some(RowDecor::default());
        }
        Ok(self.rows[row - 1].decor.as_mut().unwrap())
    }
    /// 継続/空白cellを含めた増分を課金し、既存cellの上書きは再課金しない。
    fn cells(&mut self, row: usize, end: usize) -> Result<(), ScsError> {
        self.ensure_row(row)?;
        let old = self.rows.get(row - 1).map_or(0, |r| r.grid.len());
        self.budget
            .ensure(Resource::MaterializedCells, end.saturating_sub(old))?;
        self.row_slot(row)?;
        if end > old {
            self.budget.charge(Resource::MaterializedCells, end - old)?;
            self.rows[row - 1].grid.resize_with(end, || None);
        }
        Ok(())
    }
    /// 複合印字で必要になる全予算を、row/history/gridの最初の確保より先に確認する。
    fn preflight_put(&self, text: &[u16], wide: bool) -> Result<(), ScsError> {
        let row = self.row as usize;
        self.ensure_row(row)?;
        self.budget.ensure(Resource::RecordedGlyphs, 1)?;
        let overlay = self.scale_x == FontScale::Half || self.col.fract() != 0.0;
        let mut records = 0;
        if overlay {
            records = usize::from(text != [32] && text != [0x3000]);
        } else {
            let col = self.col as usize;
            let end = col + usize::from(wide);
            let old = self.rows.get(row - 1).map_or(0, |r| r.grid.len());
            self.budget
                .ensure(Resource::MaterializedCells, end.saturating_sub(old))?;
            let blank = if wide { text == [0x3000] } else { text == [32] };
            if !(blank && (self.occupied(row, col) || (wide && self.occupied(row, col + 1)))) {
                for at in col..=col + usize::from(wide) {
                    if self
                        .rows
                        .get(row - 1)
                        .and_then(|r| r.grid.get(at - 1))
                        .and_then(Option::as_ref)
                        .is_some_and(|t| !t.is_empty() && t.as_slice() != [32])
                    {
                        records += 1;
                    }
                }
            }
        }
        if records > 0 && self.rows.get(row - 1).is_none_or(|r| r.decor.is_none()) {
            records += 1;
        }
        self.budget.ensure(Resource::DecorRecords, records)
    }
    /// 全角継続の空文字も占有とみなし、空白で全角の片側を消さない。
    fn occupied(&self, row: usize, col: usize) -> bool {
        self.rows
            .get(row - 1)
            .and_then(|r| r.grid.get(col - 1))
            .and_then(Option::as_ref)
            .is_some_and(|t| t.as_slice() != [32])
    }
    /// 本文を後の字へ更新する前に、旧glyphだけをlegacy重ね層へ残す。
    fn stash(&mut self, row: usize, col: usize) -> Result<(), ScsError> {
        let Some(text) = self
            .rows
            .get(row - 1)
            .and_then(|r| r.grid.get(col - 1))
            .and_then(Option::as_ref)
        else {
            return Ok(());
        };
        if text.is_empty() || text.as_slice() == [32] {
            return Ok(());
        }
        self.budget.charge(Resource::DecorRecords, 1)?;
        let glyph = OverGlyph {
            x: (col - 1) as f64,
            text: text.clone(),
            scale: 1.0,
            raw: self.rows[row - 1].raw.get(col - 1).copied().flatten(),
        };
        self.decor(row)?.glyphs.get_or_insert_default().push(glyph);
        Ok(())
    }
    /// 本文の情報損失に依存せず、全印字を最初から順序付きで保持する。
    fn record(
        &mut self,
        text: Vec<u16>,
        columns: GlyphColumns,
        raw: Option<u8>,
    ) -> Result<(), ScsError> {
        self.budget.charge(Resource::RecordedGlyphs, 1)?;
        let row = self.row as usize;
        self.row_slot(row)?;
        let x = self.col - 1.0;
        let end = x + f64::from(columns.as_u8()) * self.scale_x.as_f64();
        let shown = String::from_utf16(&text).expect("codec emits complete scalar");
        let display_width = if ts5250_base::width::is_full_width(&shown) {
            2
        } else {
            1
        };
        let r = &mut self.rows[row - 1];
        r.paint |= self.scale_x != FontScale::Normal
            || self.scale_y != FontScale::Normal
            || self.col.fract() != 0.0
            || x < r.right
            || display_width != columns.as_u8();
        r.right = r.right.max(end);
        r.history.push(PaintGlyph {
            x,
            text,
            raw,
            columns,
            scale_x: self.scale_x,
            scale_y: self.scale_y,
            origin: if self.scale_y == FontScale::Double {
                VerticalOrigin::FontTop
            } else {
                VerticalOrigin::Baseline
            },
        });
        Ok(())
    }
    /// 通常/全角の印字を共通処理し、historyと原版gridの更新を分裂させない。
    fn put(&mut self, text: Vec<u16>, wide: bool, raw: Option<u8>) -> Result<(), ScsError> {
        if self.row < 1
            || self.row > MAX as u64
            || self.col < 1.0
            || self.col + if wide { 1.0 } else { 0.0 } > MAX as f64
        {
            return Ok(());
        }
        let width = if wide { 2.0 } else { 1.0 };
        let row = self.row as usize;
        self.preflight_put(&text, wide)?;
        self.record(
            text.clone(),
            if wide {
                GlyphColumns::Dbcs2
            } else {
                GlyphColumns::Sbcs1
            },
            raw,
        )?;
        if self.scale_x == FontScale::Half || self.col.fract() != 0.0 {
            if text.as_slice() != [32] && text.as_slice() != [0x3000] {
                self.budget.charge(Resource::DecorRecords, 1)?;
                let glyph = OverGlyph {
                    x: self.col - 1.0,
                    text,
                    scale: if self.scale_x == FontScale::Half {
                        0.5
                    } else {
                        1.0
                    },
                    raw,
                };
                self.decor(row)?.glyphs.get_or_insert_default().push(glyph);
            }
            self.max_row = self.max_row.max(row);
            self.max_col = self
                .max_col
                .max((self.col - 1.0 + width * self.scale_x.as_f64()).ceil() as usize);
        } else {
            let col = self.col as usize;
            self.cells(row, col + usize::from(wide))?;
            let blank = if wide {
                text.as_slice() == [0x3000]
            } else {
                text.as_slice() == [32]
            };
            if !(blank && (self.occupied(row, col) || (wide && self.occupied(row, col + 1)))) {
                self.stash(row, col)?;
                if wide {
                    self.stash(row, col + 1)?;
                }
                self.rows[row - 1].grid[col - 1] = Some(text);
                if wide {
                    // 原版のraw残留はlegacy契約として維持する。paintは独自の印字rawを持つ。
                    self.rows[row - 1].grid[col] = Some(vec![]);
                } else {
                    let r = &mut self.rows[row - 1];
                    if r.raw.len() < col {
                        r.raw.resize(col, None);
                    }
                    r.raw[col - 1] = raw;
                }
            }
            self.max_row = self.max_row.max(row);
            self.max_col = self.max_col.max(col + usize::from(wide));
        }
        self.col += width * self.scale_x.as_f64();
        Ok(())
    }
    /// SO/SIは空白を描かず、冗長なshiftでもSPCCに従い位置だけ進める。
    fn shift(&mut self, kind: ShiftKind) -> Result<(), ScsError> {
        let width = match kind {
            ShiftKind::So => u8::from(*self.spcc == 1),
            ShiftKind::Si => {
                if *self.spcc == 0 {
                    0
                } else if *self.spcc == 2 {
                    2
                } else {
                    1
                }
            }
        };
        if self.row >= 1 && self.row <= MAX as u64 && self.col >= 1.0 && self.col <= MAX as f64 {
            self.budget.charge(Resource::DecorRecords, 1)?;
            self.row_slot(self.row as usize)?;
            self.rows[self.row as usize - 1].shifts.push(ShiftMark {
                col: self.col,
                width,
                kind,
            });
        }
        self.col += f64::from(width);
        Ok(())
    }
    /// FFは空pageを保存し、尾は本文があるときだけ保存する（D7）。
    fn flush(&mut self, empty: bool) -> Result<(), ScsError> {
        if !empty && self.max_row == 0 && self.max_col == 0 {
            return Ok(());
        }
        self.budget.charge(Resource::Pages, 1)?;
        self.row_slot(self.max_row)?;
        for row in self.rows.iter().take(self.max_row) {
            // 先にunit予算を検査し、join/paintコピーの確保前に拒否する。
            let line_len = line_len(&row.grid);
            let glyph_units = row
                .decor
                .iter()
                .flat_map(|d| d.glyphs.iter().flatten())
                .map(|g| g.text.len())
                .chain(
                    row.history
                        .iter()
                        .filter(|_| row.paint)
                        .map(|g| g.text.len()),
                );
            for count in std::iter::once(line_len).chain(glyph_units) {
                self.budget.charge(Resource::OutputTextUnits, count)?;
            }
        }
        let rows = std::mem::take(&mut self.rows);
        let mut lines = Vec::with_capacity(self.max_row);
        let mut raw = Vec::with_capacity(self.max_row);
        let mut shifts = Vec::with_capacity(self.max_row);
        let mut decor = Vec::with_capacity(self.max_row);
        let mut paint = Vec::with_capacity(self.max_row);
        for row in rows.into_iter().take(self.max_row) {
            let length = line_len(&row.grid);
            let line = line_units(&row.grid).take(length).collect();
            lines.push(line);
            raw.push(row.raw);
            shifts.push(row.shifts);
            decor.push(row.decor);
            paint.push(if row.paint {
                Some(PaintRow {
                    glyphs: row.history,
                })
            } else {
                None
            });
        }
        self.pages.push(LogicalPage {
            rows: self.max_row as u32,
            cols: self.max_col as u32,
            lines,
            raw: Some(raw),
            shifts: Some(shifts),
            decor: decor.iter().any(Option::is_some).then_some(decor),
            paint: paint.iter().any(Option::is_some).then_some(paint),
        });
        // FFでもDBCS/SFSS/SCD/SPCCは残す。job開始時の初期化とは異なる。
        self.max_row = 0;
        self.max_col = 0;
        self.vertical.clear();
        self.vertical_positions.clear();
        self.v_start = 0;
        self.can_clear = false;
        Ok(())
    }
    /// 縦線は行が変わったあとにだけ展開し、全必要量の検査後に確保する。
    fn flush_v(&mut self) -> Result<(), ScsError> {
        if !self.can_clear {
            return Ok(());
        }
        if !self.vertical.is_empty() {
            let count = self.row.saturating_sub(self.v_start);
            let count = usize::try_from(count).map_err(|_| ScsError::LimitExceeded {
                resource: Resource::RowSlots,
                limit: MAX,
            })?;
            let records =
                self.budget
                    .product(Resource::DecorRecords, count, self.vertical.len())?;
            if count > 0 {
                let end = usize::try_from(self.row).map_err(|_| ScsError::LimitExceeded {
                    resource: Resource::RowSlots,
                    limit: MAX,
                })?;
                self.ensure_row(end)?;
                let start = self.v_start as usize + 1;
                let new_decor = (start..=end)
                    .filter(|r| self.rows.get(r - 1).is_none_or(|r| r.decor.is_none()))
                    .count();
                self.budget
                    .sum(Resource::DecorRecords, records, new_decor)?;
                self.row_slot(end)?;
                self.budget.charge(Resource::DecorRecords, records)?;
                let lines = std::mem::take(&mut self.vertical);
                self.vertical_positions.clear();
                for r in start..=end {
                    let char_width = self.char_width;
                    let target = self.decor(r)?.v.get_or_insert_default();
                    target.extend(lines.iter().map(|(units, style)| VRule {
                        x: f64::from(*units) / 20.0 / char_width,
                        style: *style,
                    }));
                }
            } else {
                self.vertical.clear();
                self.vertical_positions.clear();
            }
            self.max_row = self.max_row.max(self.row as usize);
        }
        self.can_clear = false;
        Ok(())
    }
    /// 同座標の最初のstyleを保持する。membershipを索引化し重複探索の増幅を避ける。
    fn add_v(&mut self, units: i16, style: RuleStyle) -> Result<(), ScsError> {
        self.flush_v()?;
        if self.vertical.is_empty() {
            self.v_start = self.row;
        }
        if !self.vertical_positions.contains(&units) {
            self.budget.charge(Resource::DecorRecords, 1)?;
            self.vertical.push((units, style));
            self.vertical_positions.insert(units);
        }
        Ok(())
    }
    /// 横線の前に溜めた縦線を確定し、現在行の下端へ配置する。
    fn add_h(&mut self, a: i16, b: i16, style: RuleStyle) -> Result<(), ScsError> {
        self.flush_v()?;
        if self.row < 1 || self.row > MAX as u64 {
            return Ok(());
        }
        self.budget.charge(Resource::DecorRecords, 1)?;
        let char_width = self.char_width;
        let row = self.row as usize;
        self.decor(row)?.h.get_or_insert_default().push(HRule {
            x1: f64::from(a) / 20.0 / char_width,
            x2: f64::from(b) / 20.0 / char_width,
            style,
        });
        self.max_row = self.max_row.max(row);
        Ok(())
    }
    /// DGLの長さ/種類/選択を検査し、signed座標の意味を変えずに保持する。
    fn dgl(&mut self, len: usize, p: &[u8]) -> Result<(), ScsError> {
        if len < 2 || (len > 3 && len % 2 == 1) {
            return Ok(());
        }
        if len == 2 {
            return self.flush_v();
        }
        let Some(style) = style(p[0]) else {
            return Ok(());
        };
        if len <= 3 {
            return Ok(());
        }
        let positions = &p[2..];
        let words: Vec<_> = positions
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| signed(p[0], p[1]))
            .collect();
        match p[1] {
            0 => self.flush_v()?,
            0x40 => {
                for w in words {
                    self.add_v(w, style)?;
                }
            }
            0x80 => {
                for pair in words.as_chunks::<2>().0 {
                    self.add_h(pair[0], pair[1], style)?;
                }
            }
            0xc0 => {
                for w in &words {
                    self.add_v(*w, style)?;
                }
                if let (Some(a), Some(b)) = (words.first(), words.last())
                    && a != b
                {
                    self.add_h(*a, *b, style)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    /// 全必要byteを先に検査する。peekしたSFSSのbyteは本文から消費しない。
    fn order(&mut self, input: &[u8], i: &mut usize) -> Result<bool, ScsError> {
        let Some(&class) = input.get(*i) else {
            return Ok(false);
        };
        if ![
            0xc1, 0xc2, 0xc6, 0xc8, 0xca, 0xd1, 0xd2, 0xd3, 0xd4, 0xfd, 0xfe,
        ]
        .contains(&class)
        {
            if let Some(warn) = &self.warning {
                warn(&format!(
                    "SCS: 未定義の 2B オーダー 0x{class:x}（0x2B だけを読み飛ばす）"
                ));
            }
            return Ok(true);
        }
        let Some(&length) = input.get(*i + 1) else {
            return Ok(false);
        };
        let len = usize::from(length);
        let start = *i;
        let end = start + 1 + len.max(1);
        if end > input.len() {
            return Ok(false);
        }
        let sub = if len >= 2 {
            Some(input[start + 2])
        } else {
            None
        };
        if class == 0xfd && sub == Some(2) && (2..=4).contains(&len) {
            let Some(&h) = input.get(start + 3) else {
                return Ok(false);
            };
            // D17: len2は縦byteをpeekせずNormalへ戻す。len3だけ縦をpeekする。
            let v = if len == 2 {
                0x10
            } else {
                let Some(&v) = input.get(start + 4) else {
                    return Ok(false);
                };
                v
            };
            self.scale_x = scale(h);
            self.scale_y = scale(v);
        } else if class == 0xfd && sub == Some(3) && (len == 2 || len == 4) {
            *self.spcc = if len == 2 {
                1
            } else {
                let v = signed(input[start + 3], input[start + 4]);
                if v > 2 { 1 } else { v }
            };
        } else if class == 0xfd && sub == Some(0) {
            self.dgl(len, &input[start + 3..end])?;
        } else if class == 0xd2 && sub == Some(0x15) && len == 4 {
            if signed(input[start + 3], input[start + 4]) >= 1 && self.col != 1.0 {
                self.col = 1.0;
                self.move_row(self.row + 1);
            }
        } else if class == 0xd2 && sub == Some(0x29) && (len == 2 || len == 4) {
            let distance = if len == 4 {
                signed(input[start + 3], input[start + 4])
            } else {
                0
            };
            if distance > 0 {
                self.char_width = char_width(distance);
            }
        }
        *i = end;
        Ok(true)
    }
    /// 制御とDBCS pairの境界を一箇所で判断し、途中制御をpairへ巻き込まない。
    fn run(mut self, input: &[u8]) -> Result<Vec<LogicalPage>, ScsError> {
        let mut i = 0;
        while i < input.len() {
            let b = input[i];
            i += 1;
            if self.dbcs && self.pair.is_some() {
                if b == 15 {
                    self.dbcs = false;
                    self.shift(ShiftKind::Si)?;
                    continue;
                }
                if b == 14 {
                    self.shift(ShiftKind::So)?;
                    continue;
                }
                if b >= 64 {
                    let Some(&trail) = input.get(i) else {
                        break;
                    };
                    // D6: 未完成のleadだけを捨て、次の制御は次iterationで読む。
                    if trail < 64 {
                        continue;
                    }
                    i += 1;
                    let cp = self.pair.unwrap().decode_dbcs_pair(b, trail).unwrap();
                    self.put(units(if cp == 0xfffd { 0x30fb } else { cp }), true, None)?;
                    continue;
                }
            }
            match b {
                0 | 0x14 | 0x23 | 0x24 => {}
                13 => self.col = 1.0,
                21 | 30 => {
                    self.move_row(self.row + 1);
                    self.col = 1.0;
                }
                37 | 11 => self.move_row(self.row + 1),
                12 => {
                    self.flush(true)?;
                    self.row = 1;
                    self.col = 1.0;
                }
                22 => {}
                5 => self.col += self.scale_x.as_f64(),
                3 | 53 => {
                    let Some(&count) = input.get(i) else {
                        break;
                    };
                    let end = i + 1 + usize::from(count);
                    if end > input.len() {
                        break;
                    }
                    if b == 53 {
                        for &value in &input[i + 1..end] {
                            if value == 64 {
                                self.col += self.scale_x.as_f64();
                            } else {
                                self.put(vec![45], false, None)?;
                            }
                        }
                    }
                    i = end;
                }
                52 => {
                    if i + 2 > input.len() {
                        break;
                    }
                    let function = input[i];
                    let value = input[i + 1];
                    i += 2;
                    match function {
                        0x4c => self.move_row(self.row + u64::from(value)),
                        0xc0 => self.col = f64::from(value),
                        0xc4 => self.move_row(u64::from(value)),
                        0xc8 => self.col += f64::from(value),
                        _ => {}
                    }
                }
                40 => {
                    if i + 2 > input.len() {
                        break;
                    }
                    i += 2;
                }
                4 | 8 => {
                    if i >= input.len() {
                        break;
                    }
                    i += 1;
                }
                43 => {
                    if !self.order(input, &mut i)? {
                        break;
                    }
                }
                14 if self.pair.is_some() => {
                    self.dbcs = true;
                    self.shift(ShiftKind::So)?;
                }
                15 if self.pair.is_some() => self.shift(ShiftKind::Si)?,
                64..=255 => self.put(
                    units(if b == 255 {
                        32
                    } else {
                        self.codec.decode_byte(b)
                    }),
                    false,
                    Some(b),
                )?,
                _ => {}
            }
        }
        self.flush(false)?;
        Ok(self.pages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combined_record_budgets_reject_before_row_storage_is_materialized() {
        let mut decoder = ScsDecoder::with_limits(
            939,
            ScsLimits {
                max_decor_records: 101,
                ..ScsLimits::default()
            },
        )
        .unwrap();
        let mut job = decoder.start_job(0).unwrap();
        job.add_v(
            144,
            RuleStyle {
                dotted: false,
                weight: RuleWeight::Thin,
            },
        )
        .unwrap();
        job.move_row(101);
        // pending1+VRule100は通るが新RowDecor100で超過。row Vecはまだ確保しない。
        assert_eq!(
            job.flush_v(),
            Err(ScsError::LimitExceeded {
                resource: Resource::DecorRecords,
                limit: 101
            })
        );
        assert!(job.rows.is_empty());
        assert_eq!(job.rows.capacity(), 0);
        let mut decoder = ScsDecoder::with_limits(
            939,
            ScsLimits {
                max_materialized_cells: 0,
                ..ScsLimits::default()
            },
        )
        .unwrap();
        let mut job = decoder.start_job(0).unwrap();
        job.row = 32767;
        assert!(matches!(
            job.put(vec![65], false, Some(193)),
            Err(ScsError::LimitExceeded {
                resource: Resource::MaterializedCells,
                limit: 0
            })
        ));
        assert_eq!(job.rows.capacity(), 0);
        let mut decoder = ScsDecoder::with_limits(
            939,
            ScsLimits {
                max_decor_records: 0,
                ..ScsLimits::default()
            },
        )
        .unwrap();
        let mut job = decoder.start_job(0).unwrap();
        job.row = 32767;
        job.scale_x = FontScale::Half;
        assert!(matches!(
            job.put(vec![65], false, Some(193)),
            Err(ScsError::LimitExceeded {
                resource: Resource::DecorRecords,
                limit: 0
            })
        ));
        assert_eq!(job.rows.capacity(), 0);
    }
}
