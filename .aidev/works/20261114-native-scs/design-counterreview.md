# 設計対抗レビュー

## 事前の構造案
別contextはbaseline固定案Aよりpaint追加案Bを推奨。cell scaleだけでは旧字のstash/半桁/縦倍率を失い、行全履歴と本文/描画extentの分離が必要という反証を採用した（D3）。

## 本文round1
CHECK: findings
FINDINGS: 2
- [should] DGL H/V、SO/SI、空decor行等へ課金する具体予算がない。縦線の位置数×行数増幅を確保前に止めるcounterと小予算試験が必要 — 根拠: design.md「Decoderと資源制限」、原版scs.ts::flushV/addH/shift [conv:-]
- [should] 本文だけのhasSbcsAltではraw付きlegacy glyph/paintだけの読み差があると操作を出せない。描く全glyphも露出/初期値/切替同期の判定へ含める — 根拠: design.md「HTML描画・操作」、原版spool-html.ts::hasSbcsAlt [conv:-]

対応: D11でdecor/row-slotの累積予算と課金単位/確保前検査を追加し、表示対象の全raw付きglyphを読み差判定へ含める。rootもSFSS半幅+81の原版pagesからcheckbox不在を実行確認した。

## 本文round2
CHECK: ok
FINDINGS: 0

前回2件の解消と追記差分を再点検した。内部doccheckはround1=0件、round2=nit1件（decoderとHTMLのcounter累積単位の明記）を受け、1decodeと1renderを分けて記述した。上限2roundなので追加の内部点検は行わず、architecture/tasks/full reviewでも整合を見る。
