# SCS native modelの内部監査

## 調査範囲と前提
2026-11-15の新規利用者向け方針と本work requirementsに基づく、現在のRust製品・通常試験・example・native harnessの読解。原版repo/ACS/外部資料との照合は実施していない。下のnative仕様はrootがprimaryと最終照合するための最小候補であり、過去のNode互換を採用理由にしない。コード・stateは変更していない。

今回の前提は「通常body＋optional paint」を維持すること。paint無しを旧データと見なして拒否する設計にはしない。`Job::flush`は通常行にpaintを出力せず、rendererはその本文を通常flowで描く（`crates/scs/src/decoder.rs:463`、`spool_html.rs:432`）。

## 最小native modelと不変条件の候補
| 項目 | 保持する意味 / 旧表現との境界 | 現在の根拠 |
|---|---|---|
| LogicalPage.rows/cols/lines | ページと最終本文。検索/コピー値であり、全印字履歴から逆算しない | `model.rs::LogicalPage` (:7)、`decoder.rs::line_units/line_len` (:152/:157)、`spool_html.rs::figure` (:422) |
| raw | 本文のSBCS読替えに使う生byte。全rawを旧互換として削除しない | `report_line.rs::report_line_segs/line_has_alt` (:85/:181)、`spool_html.rs::body/has_alt` |
| shifts | SO/SIを本文flowと分けて表示するmetadata | `model.rs::ShiftMark` (:22)、`spool_html.rs::shift` (:623) |
| decor | h/vとRuleStyle/RuleWeightを保持。旧glyphだけ除去する。h/vの空をVecで統一するか、疎rowのOptionを残すかはnative storageの別選択 | `model.rs::RowDecor` (:57)、`decoder.rs::flush_v/add_h` (:490/:550)、`spool_html.rs::rules` (:598) |
| optional paint | 通常行はNone、倍率/半桁/重ね/stream幅差の行は全印字順を持つSome(PaintRow)。paint行では本文を透明semanticにし、字形はpaintだけを描く | `decoder.rs::record` (:288)、`flush` (:463)、`spool_html.rs::figure` (:418) |
| PaintGlyph | x、1pointのraw UTF16、SBCS1/DBCS2、任意SBCS raw、X/Y倍率、縦起点。DBCS raw無し、FontTop iff Double Y。有限・非負のxと分数位置を保持 | `model.rs::PaintGlyph/FontScale/VerticalOrigin` (:98/:77/:93)、`paint_extent` (:123) |
| 罫線・shift座標 | 有限の分数位置を保持。罫線はsigned SCS値から計算するため、非負制約を全座標へ一般化しない | `decoder.rs::char_width` (:140)、`flush_v` (:523)、`add_h` (:558)、`spool_html.rs::rules/shift` |
| 出力予算 | cells/row slots/全history glyph/rules/shifts/公開text/HTMLを寿命別に検査。旧glyph削除で課金内訳は変わるが、実印字履歴や罫線の課金は残す | `decoder.rs::preflight_put` (:222)、`flush` (:432)、`spool_html.rs::preflight` (:234)、`model.rs::ScsLimits` (:216) |

`OverGlyph`、`RowDecor.glyphs`、旧glyph専用描画/受付はnative modelから削除する候補。旧JSONの自動判別、旧glyph→paint変換、dual読込は本体へ追加しない。必要な外部コンバータは今回作らない。

## 二重印字表現と削除時の注意
- `Job::record`は最初から全印字をhistoryへ保持する。scale、半桁、既存rightへの重なり、Unicode幅とstream幅の差でpaintを有効にする（`decoder.rs:288–319`）
- 通常行でもjob中のhistory記録は残す。後続の重ね/倍率変更でその行がpaintになった場合、最初の通常印字も再描画する必要があるためで、flush時のoptional公開と内部記録の寿命を混同しない
- 同じ印字の別表現が`stash`のOverGlyph（:265–285）とhalf/fractional分岐のOverGlyph（:347–362）にも生成される。rendererはpaintがある行で旧glyphを描かない（`spool_html.rs:450`）。旧glyph削除後もhistory/paintの重ね順は残す
- `stash`が保存する以前の占有字と、half/fractional印字はrecord側のpaint条件と対応する。全入力について旧glyphが常にpaintに包含されるという最終保証は、削除後のnative重ね/半桁/継続桁試験で確定する。今回の読解だけを実測の代替にはしない
- gridのblank上書き抑止、全角継続cell、ページextentは旧glyph削除と別の処理。`put`からstashを除く際に通常grid更新まで消さない（`decoder.rs:365–396`）
- wide上書き時の古いraw残留は旧契約維持と明記される（`decoder.rs:383`）。native本文のrawは現在の文字種と対応させる候補だが、どのslotをclearすべきかはrootのSCS確認と新試験で決める。paint個別rawを古いgrid rawから復元しない

## 数値・表示helperの削除境界
`text::number` (:53)はryu-jsによるECMAScript数値表記であり、`text`内unit testはNaN/Infinity/負0/指数閾値を固定する。旧glyphのscale bitsを公開する`over_glyph_view`（`report_line.rs:139`）、旧NaN/Inf値をpaint検査へ巻き込まない試験（`model.rs:300`）は旧型受付の具体箇所。

一方、formatterはnativeのpaint x/scale、ページ幅、h/v罫線、SO/SI位置にも使われる（`spool_html.rs:405/591/601/607/626`）。必要なのは有限座標の適切な文字列化であり、formatterを削るだけでは表示を生成できない。新nativeの有限値検証とformatter置換を一体で行い、分数罫線位置を丸めて整数へ潰さない。ECMAScript固有のNaN/指数/負0書式が実SCSに必要という根拠は、今回のRust読解からは得られない。

`GlyphView`はpublicだが、paint側runtime consumerは`.text`だけを読む（`spool_html.rs:577–587`）。旧公開`over_glyph_view`を除くなら、paint用text処理をprivate helperへ縮め、重複するwide/scaleを返す必要性を再確認できる。paint自身のcolumns/scaleは残す。`RuleLook.pt`はworkspace内のruntime使用が見つからず、rendererはpx/styleだけを使う（`spool_html.rs:600–609`、`report_contracts.rs:154`はpt比較）。これは旧API由来の削減候補だが、未実装の印刷consumer要否はrootが決める。

`PaintExtent.row_scales`も現在のRust runtimeでは消費箇所が見つからず、model試験だけで参照される。ただしnativeで追加された情報であり、旧Node互換という理由では削除を断定しない。rightの計算とpaint検査自体はrendererが使用する（`spool_html.rs:403`）。

ryu-jsはRust crateでありNodeプロセス依存ではない。SCSの依存を除いてもTN5250が同じcrateを使うためlock entryは残り得る（両Cargo.toml:11）。

## 同時変更する製品箇所
| 資産 | 変更対象 |
|---|---|
| `crates/scs/src/model.rs` | OverGlyphとRowDecor.glyphsを削除。旧任意scaleの公開/検査例外を除去。paintとh/v/shifts/semantic modelを保持 |
| `decoder.rs` | stash、旧glyph生成、preflight_putの旧glyph/RowDecor増分、flushの旧glyph text課金を除去。record/historyとpaint有効化、grid/blank処理、罫線課金を保持 |
| `report_line.rs` / `lib.rs` | over_glyph_view/OverGlyph依存と不要な公開GlyphViewを整理。本文segs/読替え、paintのstream幅、rule描画を維持 |
| `spool_html.rs` | preflightのd.glyphsとpaint無し旧glyph分岐、has_altの旧glyph分岐、figureのlegacy_glyph、legacy_glyph本体を除去。通常bodyとpaint semantic分岐、paint-only読替え検出を保持 |
| `assets/spool.css` | `.og`だけの旧字形規則を除去（:67）。`.w`は通常本文の全角箱、`.paint-anchor`/`.semantic`/`.hr`/`.vr`/`.so`はnative表示に使用するため一緒に消さない |
| `text.rs` / `Cargo.toml` / lock | JS固有formatterをnative formatterへ置換する場合、その試験と依存も同期。raw UTF16 helper/HTML escapeは別機能として残す |

## 通常試験・保存adapterの置換
- `tests/decoder_contracts.rs::original_legacy_projection_and_warnings_match_saved_contracts` (:82)、`remaining_intentional_cases_execute_and_preserve_unmodified_legacy_fields` (:264)は旧投影一致を通常の合格条件から外す。SCS命令/EOF/状態/警告/印字/罫線のnative要件は独立試験へ移す
- 同file `known_corrections_match_independent_native_targets` (:159)、`all_eof_positions_and_next_job_state_match_independent_acs_targets` (:214)、`wide_continuation_overlap_and_repeated_paints_keep_full_order_without_legacy_glyph` (:464)は機能側の試験。旧fieldへの参照だけ外し、重ね順・FF跨ぎ累積budget・SPCC/job寿命・不完全DBCS/EOFを保つ
- `tests/report_contracts.rs`の原版関数inventory/overGlyphView67例/scale bit比較（:68/:108/:179）と旧GlyphView入力を除く。通常本文の表示/読み、paint columnsによる読み、rule px/styleのnative期待は残す
- `tests/html_contracts.rs`の旧HTML部分一致/`.og`比較（:122/:157）、paint-page内旧glyphを使った二重描画防止（:221/:274）、巨大legacy textの試験（:355）は新modelへ置換。通常bodyとpaintの単一可視層・raw-only読替え・semantic選択・幅差・空/escape・累積出力上限はnative試験として保持する
- `model.rs`内の旧NaN値を温存する試験（:300）と`report_line.rs`内のlegacy対paint比較（:210）は削除/縮小。paintの有限値/1point/raw制約、extentと補助面/孤立unit試験は残す
- `tests/support/projection.rs::page`は旧optional/旧glyphとpaint除外スイッチを持つ。旧Node shapeを正典にせずnative専用投影へ整理する。`support/html_values.rs::pages`、`support/report_values.rs::number/field`の旧タグ復元は通常入力境界から外す。旧比較資料を残しても通常試験の必須条件にはしない
- `examples/scs_decode_probe.rs:4`はtests/support/projection.rsを共有しているので、通常試験adapter撤去と同時にnative投影へ接続し直す。単にsupportを削るとexample buildが壊れる

## example・GUI資産の同期
`scs_html_fixture.rs::fixture`のmainはSCS由来ページに旧glyph専用行を追加する（:17–50）。この追加行を除くか、同じnative機能を検証するpaint/通常bodyの独立fixtureへ置換する。`raw-legacy` (:58)は旧glyphだけを入力するので削除対象。`raw-paint` (:76)は本文空でも印字rawで読み替えるnative機能、`width-mismatch` (:54)はSBCS stream幅と字形幅の差であり削除対象にしない。

| 資産 | 同期事項 |
|---|---|
| `scripts/scs-html-native-cases.json` | raw-legacyの除去/置換、nativeケース名とstep数。現4case/84stepを新仕様の固定値として温存しない |
| `scripts/scs-html-native-probe.js` | glyphsのraw-legacy枝、mainのold glyph数/読取/clip期待、selection/initialize/plan分岐。新caseでも通常body・paint・両読み・7font・罫線・空ページ・trusted操作・copy/print CSSを意味ベースで検証する |
| `scripts/scs-html-native.py` / `.ps1` | 両方manifest駆動であり、共有JS/manifestを同じものへ接続する。ケース脱落検証/step集合の厳格さ、owned child/GUI cleanup/有限deadlineを弱めない |
| `scripts/scs-html-native-checks.ps1` | manifestから期待結果を作るhelper検査と欠落/重複拒否を再実行。新ケース集合で一致を確認 |
| `README.md` / `contracts/scs/README.md` / `docs/reference/scs-compatibility.md` | 旧glyph/旧shape/JS数値仕様/固定ケース数を新native説明へ更新。native機能・確認OS・未確認の印刷/IME/アプリ結線を分ける |

D32のdirect Nch ruler/許容1.6を含む座標検査は、旧データ互換ではなく実CSS測定の誤差対策なので維持する。center/baseline/scroll/semantic幅差の検査を旧fixture撤去のついでに削らない。

## rootによる最終確定が必要な点
1. finite fractionalの許容域・外部constructed modelのh/v/shift異常の拒否方針。signed罫線を0へclampする理由は現在のRustには無い
2. 本文wide上書き時のraw修正規則と、通常bodyが表すコピー値。印字履歴とは別の意味を保ったnative試験を用意する
3. RuleLook.pt/GlyphView/PaintExtent.row_scalesの残すべきnative consumerがあるか。現在のruntime使用と将来必要性を区別する
4. 旧比較fixtureを隔離して保存するか削除するか。通常native試験/compiled exampleから旧投影を必須にしないことが先決で、資料を残すための本体fallbackは置かない
