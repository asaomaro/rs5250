# Walkthrough: SCS本文・印字履歴・自己完結HTML

全ジョブSCSの復号、公開model、report-line、帳票HTMLを独立した`ts5250-scs`へ追加した。原版本文との契約を残し、失われていた倍率・重ね印字をpaintへ保持する。製品の直接依存はbase/ebcdic/ryu-js=1.0.3で、serde_jsonはdevのみ。ホスト取得・保存先・アプリ監査は呼出側が所有する。

最終検証は[test-result.md](test-result.md)を正典とする。T7文書は当時のsnapshotであり、ここでは最終test実施後の実証範囲を示す。工程の承認・親計画の完了・deliverとは区別する。

## 処理フロー

```mermaid
flowchart TD
  Input[1ジョブの全SCS bytes] --> Decoder[decoder: 制御とDBCS境界]
  Base[base: 幅・空白・font] --> Decoder
  Ebcdic[ebcdic: SBCS / DBCS表] --> Decoder
  Budget[private累積budget] --> Decoder
  Decoder --> Model[LogicalPage: 本文 / raw / shifts / decor / paint]
  Model --> Report[report_line: 可視字・幅・読み]
  Model --> Html[spool_html: legacyかpaintを選択]
  Report --> Html
  Base --> Html
  Budget --> Html
  Html --> Utf16[自己完結raw UTF16 HTML]
  Utf16 --> Save[example: 明示的USV / UTF8保存]
  Save --> Native[実WebKitGTK / WebView2]
  Original[明示実行する原版Node oracle] -.-> Fixture[原版観測fixture]
  Acs[独立したACS実測] -.-> Targets[修正 / EOF目標]
  Fixture -.-> Tests[Node / 原版 / ACSを起動しないRust試験]
  Targets -.-> Tests
```

decoderのinstanceに残る可変状態はSPCCだけ。次decodeでは他のjob状態と予算を作り直す。FFは空pageも閉じ、grid/raw/装飾/履歴/縦線と行桁を戻すが、DBCSモード・SFSS・SCD・SPCC・累積予算は残す。chunk結合とジョブ境界は呼出側の責務である。

本文とpaintを同じ印字入口で更新し、paintを最終gridから復元しない。旧raw残留はlegacy投影として保持する一方、新glyphのrawはその印字入力に由来する。最大印字右端より前の再印字を保守的に検出し、wide継続桁の上書きも全履歴から描く。paint行はSVGだけを可視描画し、本文は透明な検索/選択値として残す。旧glyphとの二重描画を避け、透明本文の幅もsheet内へ制限する。

## 読む順と実装位置

位置は最終test対象の凍結sourceに基づく。

| 入口 | 点検する判断 |
|---|---|
| [model.rs:7](../../../crates/scs/src/model.rs#L7)、[paint_extent:123](../../../crates/scs/src/model.rs#L123) | raw UTF16とOptionを保持。本文colsと描画extentを分離し、新paintの有限位置・単codepoint/孤立unit・行対応等を検証 |
| [decoder.rs:47](../../../crates/scs/src/decoder.rs#L47)、[order:614](../../../crates/scs/src/decoder.rs#L614)、[run:687](../../../crates/scs/src/decoder.rs#L687) | 全ジョブAPI、必要命令長の先行検査、DBCS後続制御を巻き込まない処理 |
| [preflight_put:223](../../../crates/scs/src/decoder.rs#L223)、[record:289](../../../crates/scs/src/decoder.rs#L289)、[flush:426](../../../crates/scs/src/decoder.rs#L426) | 確保前の複合予算、順序付き履歴、trim後の出力課金、FF/jobで異なる寿命 |
| [budget.rs:17](../../../crates/scs/src/budget.rs#L17)、[flush_v:490](../../../crates/scs/src/decoder.rs#L490) | checked加算/乗算、装飾本数×行数の増幅・固定行上限を展開前に検査。pageごとにcounterを戻さない |
| [report_line.rs:85](../../../crates/scs/src/report_line.rs#L85)、[paint view:149](../../../crates/scs/src/report_line.rs#L149) | 原版の先頭判定・UTF16反復・桁添字・区間境界。legacyはUnicode幅、paintは印字時columnsで読み替える |
| [spool_html.rs:74](../../../crates/scs/src/spool_html.rs#L74)、[measure_body:462](../../../crates/scs/src/spool_html.rs#L462) | 独立render予算、共通escape、巨大本文のexact出力量を全行clone前に検査。legacy glyphは借用 |
| [figure:394](../../../crates/scs/src/spool_html.rs#L394)、[paint_glyph:575](../../../crates/scs/src/spool_html.rs#L575)、[spool.css:84](../../../crates/scs/assets/spool.css#L84) | 本文/SVGの分離、0幅inline anchor・非zero viewport・横縦倍率・明示layout extent、semantic幅の制約 |
| [共通manifest](../../../scripts/scs-html-native-cases.json)、[共通probe](../../../scripts/scs-html-native-probe.js#L184) | 両OSで同じケース集合・期待step・操作/幾何/選択/print判定を使用。case脱落も失敗にする |
| [Linux wrapper:170](../../../scripts/scs-html-native.py#L170)、[Windows wrapper](../../../scripts/scs-html-native.ps1) | 子環境とprofileの隔離、所有window/process・期限・native入力。共有測定JSは製品HTMLへ混ぜない |

## 契約と意図した差

[原版採取器](../../../reference/scs-oracle/generate.mjs#L133)は明示実行する参照専用資産で、未作成の原版外snapshotへだけ出力する。108個のsrc/dist/宣言/package指紋とsource commit/runtimeを記録し、文字はUTF16、意味上の数値はf64 bits、長い同一配列はlossless RLEで保存する。

[原版fixture](../../../contracts/scs/fixtures.json)と[独立修正目標](../../../contracts/scs/corrections.json)・[EOF目標](../../../contracts/scs/eof-corrections.json)を混同しない。Rust型外の観測も消さず親T13へ残す。原版decoder typed1,649件、report691件、HTML45件、primitives32件に加え、39修正case/262checksとEOF1,132入力・次job sentinelを比較した。EOFの実ACS別起動2回は一致し、6件のbounds例外は再現せず確定prefix/SPCCと安全な尾処理を目標とする。

主な差は[decisions.md](decisions.md)のD4/D6/D8/D10/D17：SBCSの0xFF空白、DBCS途中制御と不完全命令、290のDBCS930組合せ、日本語未定義pairの表示、SFSS長さ別のpeek/縦倍率リセット。倍率・重ね印字・raw-only読み替え・旧wide箱・focus・semantic幅の修正も別の根拠として記録した。同期消費だけの書式を全描画対応と主張しない。

## 実証と残る境界

最終roundは154 passed：Linux Rust67、Windows Rust66、既存起動10、SCS native case8、Windows helper2、実機比較1。WindowsのUnix専用1試験はcfg対象外。compiled試験67のNodeなしPATH再実行、fixture内assert、native84step、変異/再採取は重複加算しない。fmt/clippy/workspaceとexamples build、全受入基準11/11も成功した。詳細は[test-result.md](test-result.md)と[review.md](review.md)。

両実WebViewは4case/84stepを共有し、3caseは2読みに各7font候補、幅差caseは1読み・7候補を確認した。trusted key/click/wheel、各stepのfocus/identity、SVGと旧glyphの位置/倍率/clip/extent、Selection文字列、print CSSの全page/区切りを検査した。case省略・偽key・倍率/reading/focus・予算/確保順・semantic制約等の変異を検出して復旧した。7候補は7書体の導入を意味しない。

[実機比較](live-evidence.json)は既存spoolをread-onlyで2回取得し、3589bytes一致、明示273設定の原版/Rust legacy投影3pageとACSコアを確認した。本文・識別子を保存せず、ホスト資産を作成/削除していない。スプール自体のCCSIDは独立取得していない。

全ACS書式/設定/実紙、OS clipboard、物理印刷/PDF、IME、macOS実機は未確認。DOM SelectionとCSS print mediaをこれらの代用にしない。hostserver/PrinterSession/アプリUI/PDFの結線、設定/秘密/storage移行、認可・全API/MCP・各frontend/FFI、frontend build/testのNode排除、最終資源/長時間運転・配布は[親計画](../20261114-rust-webview-migration/tasks.md)へ残す。
