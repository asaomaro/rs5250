# 仕様: SCSの本文・印字履歴と自己完結帳票

## 概要
新規ts5250-scsが、SCSの1ジョブ全バッファから既存本文modelと必要な印字履歴paintを生成する。report-lineのpure処理と自己完結HTMLを同じmodelに接続する。Nodeを製品/通常試験に持たず、原版合成契約とACS根拠・両native WebViewで検証する。

## 設計方針
原版の公開値/本文は契約として保存し、ACS原典/実測で覆った既知差は修正する。検索/コピー用の本文と描画用の順序付きglyphを分け、倍率の情報を既存gridへ無理に押し込まない。原版の情報損失を完成契約へ固定する案はD3で退けた。新しい描画行はpaintを唯一のglyph描画にし、旧decor.glyphsを同時描画しない。旧ページはpaintなしのfallbackで扱う。

## 対象範囲
research A1〜A8の新規SCS crate/model/text/decoder/report_line/spool_html/CSS/契約試験/example、原版専用oracle/fixtures、両OS native HTMLチェック、README/親T9/工程記録。baseの既存whitespace moduleと関数をpublicへする（実装/集合は変えない）。root workspaceにSCSを追加する。既存ebcdic/server/desktopの製品挙動は変えない。

## 依拠する既存の事実
- research F1〜F4/A1: 原版ScsDecoderは全ジョブAPI、spccだけdecode間継承、FFとdecodeで異なる初期化、全commands/EOF/局所MAXとraw残留。実装箇所はscs.ts::decode/skip2b
- F5〜F7/A2,A3: report-lineのUTF16/桁/読み・HTMLのmetadata/escape/CSS操作、raw重ね字の切替差。spool-html.ts::decorHtml/TOGGLE_CSS/renderSpoolHtmlとReportText.vue
- F8,F9,F17〜F20/A5とacs-evidence: 実ACSのJPS table・FF/pending・0xFF空白・DBCS制御・有効Katakana設定290・SFSSの字体適用。rootが原典と実行を確認した
- F11〜F14: 原版再実行と実機read-only二重取得、両native engineのkey/focus/表示切替。live-evidenceに匿名化数値を保存
- F15: ryu-js1.0.3の公式Cargo/説明と4108値の独立比較。F18/D9: SVGの縦基準/中央/明示extentの両engine実測
- A4: 既存base::width/evidence_fonts/whitespace、ebcdic::Codec。baseのJS空白関数はprivateなのでSCSと共有するため公開する

## インターフェース / データ構造
### 公開model
`model`を公開する。文字はVec<u16>で、孤立surrogateも保持する。便利なstr→UTF16変換は通常のencode_utf16でよく、暗黙のlossy化はしない。

- `LogicalPage { rows:u32, cols:u32, lines:Vec<Vec<u16>>, raw:Option<Vec<Vec<Option<u8>>>>, shifts:Option<Vec<Vec<ShiftMark>>>, decor:Option<Vec<Option<RowDecor>>>, paint:Option<Vec<Option<PaintRow>>> }`。decodeは原版同様raw/shiftsを常にSome、decorは必要時だけSome。paint未指定/行Noneは旧描画。rows/colsは原版の本文extentとして保持し、新paintの描画extentと混ぜない
- `ShiftMark { col:f64, width:u8, kind:ShiftKind }`、`OverGlyph { x:f64,text:Vec<u16>,scale:f64,raw:Option<u8> }`、`RowDecor {glyphs:Option<Vec<OverGlyph>>,h:Option<Vec<HRule>>,v:Option<Vec<VRule>>}`。RuleStyleはdotted bool/RuleWeight enum、HRuleはx1/x2、VRuleはx。位置と倍率は原版の浮動小数を保持し、原版optionalの未指定と空配列を区別する
- `PaintRow { glyphs:Vec<PaintGlyph> }`。`PaintGlyph { x:f64,text:Vec<u16>,raw:Option<u8>,columns:GlyphColumns,scale_x:FontScale,scale_y:FontScale,origin:VerticalOrigin }`。GlyphColumnsはSbcs1/Dbcs2、FontScaleはHalf/Normal/Double、originはBaseline/FontTop。1 glyphのtextは1 code pointまたは孤立unit。順序は印字順。rawはそのglyphに由来するSBCS byteだけで、上書き後のrawGridから再構成しない
- `paint_extent(page)`は純粋に最大x+columns×scaleXと行ごとのscaleYを返す。本文colsとは別の描画寸法。HTMLはこれとfontに応じた安全なlayout余白を使い、SVGのvisual overflowだけへ依存しない

### Decoderと資源制限
`ScsDecoder::new(ccsid:u32)->Result<Self,ScsError>`、`with_limits(ccsid,ScsLimits)`、`set_warning_sink(Option<Arc<WarningSink>>)`、`decode(&mut self,&[u8])->Result<Vec<LogicalPage>,ScsError>`。WarningSinkはFn(&str)+Send+Sync、未設定は無出力、panicを捕捉しない。callback/アプリ監査の所有をSCSへ移さない。shared loggerを利用するcallerはbaseから取る。

Codecはebcdicの通常factoryだけを使う。290だけはSBCS290＋DBCS930を組み合わせる（D8）。pure300/16684等の未対応は元のCodecErrorを保持する。37/273/1027は原版の純SBCSで、SO/SIを印字しない（D7/1027はACS有効UI設定とは主張しない）。aliasはcodec側のcanonical化に従う。

`ScsLimits`の既定: input bytes64MiB、pages4096、materialized cells4194304、recorded glyphs1048576、decor records1048576、row slots262144、output text units16777216、HTML units33554432。row/colの固定上限は32767。callerは明示limitsを与えて予算を変更できる。ゼロ予算も有効であり、超えればtyped `LimitExceeded{resource,limit}`、部分page列を成功として返さない。decoder用counterは1decodeの全pageを通した累積で、FFで戻さない。HTML用counterは独立した1回のrender全体へ課金し、pageごとに戻さない。HTMLはmax_pages/row slots/decor records/glyphs/HTML unitsを描く入力/出力へ検査し、decoderのinput bytes/cells budgetを流用しない。cellsはgridの空白/継続を含む新規cell、glyphsは公開paintの有無に関係なく全内部印字履歴へ課金する。decor recordsは各ShiftMark/OverGlyph/HRule/VRule/新規RowDecor/新規pending縦線へ1件ずつ課金する。row slotsは内部grid/raw/shifts/decor/paint historyが必要とする行添字の最大extentの増分をpageごと課金し、疎な遠方行でも無料にしない。text unitsは出力lines/legacy glyph/paint glyphの各UTF16長へ課金する。既存slotの上書きは新規cellとして二重課金しないが、新しい印字履歴は課金する。縦線の行数×本数、row extent、出力sizeをchecked算術で先に検査し、超過時は巨大Vecの確保や展開loopへ入らない。position0/範囲外の印字無視等、原版の非確保移動の意味は保持し、実際の巨大確保だけを黙って切らない。失敗/panicで処理済みspccをロールバックしない。

### Pure report API
`report_line_segs(&[u16], &[Option<u8>], Option<SbcsReading>)->Vec<ReportSeg>`、`line_has_alt`、`displayable_char(&[u16])->Vec<u16>`、`over_glyph_view`、`rule_look`を提供する。SbcsReadingはKana/Latin、ReportSegはText{text,alt:Option<...>}とWide{text}。原版F5の先頭判定/UTF16反復/flush境界/桁添字/weight値を維持する。base幅判定へ渡せない孤立unitはwide=falseで保持する。

### HTML API
`render_spool_html(pages:&[LogicalPage], meta:&SpoolHtmlMeta, style:&SpoolHtmlStyle)->Result<Vec<u16>,ScsError>`と明示limits版を提供する。戻り値はraw UTF16。保存用には呼出側がUTF8へのUSV置換を明示選択する（原版Node fs.writeFile(string)の保存段と同じ境界）。通常例示はString::from_utf16_lossyをその保存段だけで使う。

SpoolHtmlMetaのcaptured_at/session_id/host/spool_id/title/noteはOption<Vec<u16>>。title Noneだけ既定、空titleは保持。他metaは非空時だけ表示。Styleはshift_marks Option<None/Dim/Strong enum>、sbcs Option<{host:Kana/Latin,initial:Option<...>}>、font Option<Vec<u16>>。fontは整形式ならbase::evidence_font_indexで選択し、未知/非整形式は0（修復して既知IDにしない）。時計/乱数/外部CSS/JS/font/imageを使わない。

数値のCSS/見出し補間はryu-js=1.0.3のsafe BufferでECMAScript形式にする。新paintのxは有限・非負、glyph/enum/行対応は検証しInvalidPaintで拒否する。既存decorのf64は原版のnumber域を保存し、NaN/Inf/負数も文字列へ安全に出す。rows/cols/raw等のRust整数型に無いJS数値/任意containerは原版観測へ保存し、FFIの親T13へ残す。正常なdecoder値の互換と混ぜない。

## 振る舞いの詳細
### ジョブ・ページ・コマンド
全bufferを一度decodeし、受信chunkごとの呼出しへ変えない。spccだけinstanceに残す。FFは空pageも作りgrid/raw/shifts/decor/paint/縦線を閉じ、row/colを1へ戻す。mode/幅/字幅/spccはFFを越えて維持し、decode開始でspcc以外を戻す。末尾本文はD7で保持する。

原版のCR/NL/IRS/LF/VT/HT/BS、TRN/ATRN、PP、SA/GE/VCS、2Bの既知classとSPCC/SFSS/SSLD/SCD/DGLをA1どおり実装する。未知2Bは原版warn全文を出し2Bだけ捨て再解釈。同期のために読むだけの書式は対応済み描画と主張しない。SSLD/SCD/DGLのsigned値/len検証/縦線重複とflushを保持する。

既知差: D4のSBCS0xFF空白、D6のDBCS途中制御と命令全長検証、D8の290DBCS、D10の完全な未定義日本語DBCS pairのU+FFFD→U+30FBを修正する。SFSSは横byteだけでなく縦byteも保持し、len2は横peek、len3は縦も命令外の次byteをpeekするACSの規則を安全な境界で扱う。必要なpeekがEOFなら命令を適用しない。長さ4は両byteを消費する。倍率は08=.5/20=2/その他1、垂直起点はsY>1でFontTop、それ以外Baseline。

### 印字と本文
内部grid/raw/legacy decorの更新は原版を保持する（wide上書きの古いraw残留も観測どおり記録し、paintに使わない）。別の行履歴へ印字時のx/text/raw/columns/scaleXY/originを記録する。正規格子の字も最初から記録し、後の倍率/半桁/重ね打ちで過去の情報を失わない。

行に倍率・半桁位置・過去の印字右端より前に来る再印字（wide継続桁への上書きも含む）・SBCS/DBCSの占有幅とUnicode表示幅の不一致がある場合、全履歴をpaintとして公開する。それ以外はpaint行Noneで旧経路を保ち、無用な描画差を増やさない。空白は旧字を消さず、履歴にも記録できるが本文の空page判定を変えない。glyph予算は履歴記録時から数え、公開時だけの制限にしない。

### HTML描画・操作
通常行はreport_line_segsとlegacy decorを描く。paint行は同じ本文を検索/コピー用に保持し、文字の可視描画だけをpaintの印字順へ切り替える（本文は透明、paintはaria-hidden/user-select:none）。legacy decor.glyphsを併描しない。罫線/SO・SIは両経路共通で別に描く。raw付き旧glyph/paintも現在の読みをCSS va/vbで切り替える（D5）。表示コード操作を出すかは本文のline_has_altだけでなく、実際に描くlegacy glyph/paintのraw付きSBCSにも差があるかで判定する。paint行は採用paint、fallback行はlegacy glyphを対象とし、raw-onlyの半幅字でもcheckbox/初期host・initialを正しく出す。paintの読み替えはUnicode幅から復元せず印字時GlyphColumns::Sbcsとrawを使う。旧wide glyphの箱は基礎2chにし、scaleを二重適用してclipしない。

paintは0サイズinline anchorをセル左へ置く。sY>1はvertical-align:text-topとdominant-baseline=text-before-edge、他はbaseline/alphabetic。SVG viewportをcolumns ch×1em、text x50%/text-anchor middle、外g scaleXYで描く（D9）。figure幅は本文とpaint右端の最大を用いる。sheet高さもpaint行/倍率を収めるlayout寸法を確保し、全候補fontと両OSのglyph rectがpaperのscrollable領域へ収まることを受入で確認する。font依存を固定pxへ丸めない。

原版と同じnative input/label＋CSS checkedを使い、theme/読みcheckbox、SO・SI3値/font7候補/page radioを維持する。初期値・先頭page、即時反映・非保存、font未検出でも選択可を保つ。inputのDOM順も原版を保つ。focus-visible時に対応する可視labelへoutlineを加える。DOMの再生成/再読込/JS handlerを必要としない。print CSSは全figureとページ区切りを保持する。実OS印刷・IME/アプリUIの検証ではない。

## 契約の保存と検証
原版専用oracleは既存3採取器と同様、明示CLIで原版外の未作成先にだけ出力し、envをPATH/Windows必須以外継承せず、pure関数だけを使う。src/dist/declaration/packageのSHA/commit/Node版、入力/出力/警告のraw UTF16・tagged NaN/Inf/負0/undefined/optionalを記録する。実採取binや実機本文はコピーしない。

保存scopeはoriginal_replay、intentional_correction、js_observationを分ける。全対応commands・全byte分類・EOF切断・FF/decode状態・signed/limit境界、全codec/alias/未知、report関数とHTML設定/メタ・全候補/escape/幾何を合成入力で採取する。既知差の原版値を捨てず、ACS数値証拠/独立した目標assertと対応付ける。新paintの全記録/extentは原版から捏造せず、入力の印字列とACSのcommand/倍率観測を根拠に独立期待値で検証する。

通常Rust試験は保存済み値だけを読み、Node/原版/ACSを起動しない。GUIはcompiled exampleが合成HTMLを出し、Python gi WebKitとWindows実Tauri/WebView2のloopback CDPで操作/座標/印字数/clip/focus/切替を確認する。WindowsのCDP追加環境はtestの子だけ、製品既定で有効にしない。検証用app marker等を足す場合はprobeコピーだけで、生成HTML自体へ混ぜない。smokeCommandsへ新しいnative HTML検証を追加する。

## ドメイン固有の考慮
ACSの独占表現は写さず、原版Apache-2.0資産と自作probeの出所を区別する。安全な既存spoolの二重取得は確認済みで、Rust実装後も同じ経路で匿名化比較する。ホスト資産を作成/削除しない。全ACS書式/全設定/紙の完全一致、TS外部提供形態や未結線のhostserver/プリンター/PDF/UI/macOSは親の未完了へ残す。

## エラー処理 / 異常系
unsupported codecは元の原因を保持。既知命令の不完全尾は適用せず、既処理分をflushする。rawの未知/欠落は読み直さない。resource limitとInvalidPaintはtyped errorで、panic/巨大確保/黙った切詰めへ倒さない。warning sinkのpanicは伝播し、spccの処理済み更新を巻き戻さない。HTMLの文字値は本文/属性とも同じescapeへ通し、paint scale/positionsの新しい入力は検証する。

## 受け入れ基準との対応
- AC1: A1/F2〜F4とACS A5/F8,F19,F20およびD10の入力から全commands/状態/EOFと対応範囲を保存・再生し、未知/未対応を列挙する
- AC2: A1の原版論理ページとACS F9,F17〜F20、D3の反証入力から本文/装飾/paint/extentを検証する
- AC3: A2/F5の全公開処理をUTF16/tagged契約で比較する
- AC4: A3/F6,F7,F11とnative F13,F14,F18の合成pages/meta/style/paintでHTML/escape/自己完結/描画と差を検証する
- AC5: A6,A7の出所付きfixture・純粋依存・compiled tests/NodeなしPATHを確認し、元base/EBCDICも実行する
- AC6: A8と既存smokeを両OSで実行し、親T9のsliceと未完了を更新する
- AC-I1: 原版renderSpoolHtml/初期checkedに由来する同じ合成artifactを両nativeで開き、設定とpage0・非保存を確認する
- AC-I2: TOGGLE_CSS/入力群に由来する帳票操作ケースを使い、2値/3値/7font/pageの即時反映を測る
- AC-I3: F13/F14のnative入力経路でTab/Space/矢印を送り、trusted eventと実際のchecked/visible pageを確認する
- AC-I4: 同じnativeケースでactiveElementと文書identityを前後比較し、focus-visible outlineを確認する
- AC-I5: F18の倍率/extent反例、A3のraw/shifts/decorと新paintの混在を両nativeで描き、桁・clip・読み/コピーとprint CSSを測る
