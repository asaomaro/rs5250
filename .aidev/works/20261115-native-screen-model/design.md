# 仕様: native screen modelとpure参照・文字規則

## 概要
文字と物理桁・生byteを別に扱うcheckedなowned Screenを追加する。外部へは秘匿済みsnapshot/text/searchだけを公開し、旧TS型・sentinel・旧JSON readerは作らない。完全命令適用/編集/Session/新UIは後続。

## 設計方針
D2/D3に従い、thinな旧helper移植よりnative modelを真実にする。geometry、attribute、field、cell、readonly参照、静的入力規則をscreen内で所有する。既存base/ebcdicを所有元から使い、wire状態・WireLimitsを変更しない。データを検査してからprivateに所有し、成功後は不整合なpublic mutationができない形にする。

## 対象範囲
新規 `crates/tn5250/src/screen/{mod,error,limits,geometry,attributes,field,model,reference,search,validation,character_class}.rs`、native tests/data、docs。`lib.rs`にscreen入口を追加。検証用の旧shape adapterや反射inventory、通常buildにJava/Node generatorは追加しない。

## 依拠する既存の事実
research F1–F13とinternal-anchorsが根拠。特にACSはhost/text/DBCS面と位置単位を分ける（F2/F3）、32属性とCS9値/hidden色の破棄（F4）、定義順FFTと完全dispatcherの差（F6/F7）、char-kernelとsigned/DBCS/検算の別責務（F9–F12）。現Rust入口/codec/診断/limitsはinternal-anchors F1–F6の実symbol。これら以外の完全編集やhost形式の一般化は未確認とし、本設計の既存事実にしない。

## インターフェース / データ構造
### geometryと費用
- `Geometry::new(rows:usize, cols:usize, &ScreenLimits)`。両辺正、checked積、Cells上限。0起点の`position(row,col)`, `row_col(position)`は範囲外をerror。`len`、明示したforward/backwardの一桁wrapは有効位置だけを受ける。既存terminal_type::ScreenSizeは申告語彙のまま維持
- ScreenLimitsはCells=16384、Fields=1024、RawBytes=65536、TextBytes=65536、QueryBytes=16384、Matches=16384、Work=8388608を既定とする。値0も有効。ACSの既定画面サイズ/600欄という観測と、新製品の安全予算は同一視しない。callerの事前Vec確保は保証外だが、関数内のclone/展開/索引は検査前に行わない
- 借用dataを走査するconstructor費用、各query/outputの費用を分ける。checked add/product、同一callの累積Work。比較/欄走査/出力scalarを各1、query正規化/検索比較も各1として課金。失敗時に既存Screen/外部counterは変わらない

### 属性と欄
- `DisplayAttribute`はvalidated raw byte20..3Fをprivate保持し、色・反転・下線・点滅・CS・nonDisplayを照会する。unknown byteをDEFAULTへfallbackしない。defaultは明示20
- 7色とフラグはF4の数値表。hidden2F/37/3Fのhost指定色は保持する情報保持例外（実planeでgreenへ落ちることを二run確認）。nonDisplayはそのまま秘匿に使う。source表の表現は写さず数値と自分の式/表で実装する
- `FieldSpec`は開始position、表示長、FFW、DisplayAttribute、DBCS種別（None/Only/Pure/Either/Open）、continued segment（None/First/Middle/Last）、progress（Progression::None=未指定、Sequential=FCW8800の存在、To(usize)=standard-listの1起点番号、To(0)は不正、D7）、Unicode欄（CCSIDと最大返却byte（Option<u16>）、任意）、self-check（None/Mod10/Mod11）を持つ。文字本文を重複保持しない
- FFWは既存wire定数で解釈し、8shift種別・bypass/MDT/dup/auto-enter/field-exit/monocase/mandatory/adjustを照会する。未知reserved bitは元u16に保持し、独自JS enumやexport mapは作らない
- 欄の開始+長さは画面内・長さ正。Only/Eitherは4以上偶数、Pureは2以上偶数、signedは2以上、None/Openのself-checkは33以下（Only/Pure/Eitherは前記DBCS長規則が優先、D5）。continuedは同一物理行。Toのprogress先はscrollbar無しのstandard list（continued None/Firstだけ）の有効番号。Sequentialはtarget0でも進行機能の存在を保持する。完全continued chain/ENPTUI/wordwrapのediting stateはこの型に捏造せず後続で追加する
- 宣言順を維持し、並べ替えない。重なる欄を一律拒否せず、field_atは最初に範囲が合う定義を返す。秘匿は重なる全hidden欄の和集合とし、先の可視欄で隠し情報を露出させない。IDはこのScreen内の定義index。旧文字列idや旧保存ID解決を持たない

### cellと所有/公開境界
- `CellSpec { content:CellContent, attribute:DisplayAttribute }`。CellContentはNull、Glyph{ch:char,columns:One|Two,raw:RawGlyph}、Trail、Attribute、ShiftOut、ShiftIn、Control(u8)。RawGlyphは1..4byteの固定長小配列+長さ、Debugは長さのみ。未知host文字は表示replacement charと元rawで情報を保てる。raw→textのcodec解釈は将来のproducerが所有し、modelはshapeを検査する
- attribute cellはDisplayAttributeのrawに対応するもの。SO/SI/controlを文字の私用面や孤立surrogateへ埋めない。Controlのbyte集合は既存is_control_dataの05..0D/16..1Bと、Dup1C/FieldMark1E。00/0E/0F/属性20..3Fはそれぞれ専用variantだけで表す
- Glyph Twoの直後にはTrailが必要、Trailは直前Twoと対応。行末から次行への隣接は可、最終screen端を超えるpairは拒否。One/Glyphの文字幅をUnicodeだけから推測しない。Null/Shift/Attribute/Controlは1物理桁
- `NavigationState { cursor_progress:bool }`は欄とは独立の進行global状態、default=false。`Screen::new(geometry,cells:Vec<CellSpec>,fields:Vec<FieldSpec>,navigation:NavigationState,limits)`は借用preflightでcell数が積と一致、全metadata/shape/field範囲/progress/累積raw/text/workを検査してから所有する。rawとcellsはprivate、今後の同crateのdatastreamにだけ内部borrowを許す。Screen/CellSpec/FieldSpec/RawGlyph/errorのDebugに文字・raw・queryを出さない
- `snapshot(&limits)->PublicScreen`は全cellの固定geometryと属性/欄metadataを持つがrawを持たない。hiddenはcell属性または含むいずれかの欄属性で決め、型を問わずBlankとして出す。Twoはlead/Trailのどちらかがhiddenなら両桁をhiddenにする（行/欄境界も同じ）。snapshot/text/searchが同じspan-awareな公開token walkerを使い、片側のchar/Trailだけが残らない。可視Glyphはcharとcolumns、Trail/Shift/Attribute/Controlはtyped metadata。公開scalarを作る前にmaskする。snapshotはNavigationStateもmetadataとしてコピーする。private rawを取り出すpublic escape hatchは作らない

## 振る舞いの詳細
### 参照/テキスト/欄
- `field_at(position,&limits) -> Result<Option<FieldId>,ScreenError>`、`field(id) -> Option<&FieldSpec>`はmetadataのみ。位置はchecked、ID不存在はNone
- `text(&limits)->String`と`row_text(row,&limits)->String`は公開semantic値。可視Glyphを1scalar、Trailを省略し、Null/Shift/Attribute/一般controlはspace（07だけ既存control_data_textに従いDEL）、Dupは'*'、FieldMarkは';'。hiddenは常にspace。trim/改行挿入はしない。row境界で跨ぐTwoはlead側に文字を出す。文字列byte/scalar長を物理位置と呼ばない
- `next_input_start(position,&limits)`と`previous_input_start(position,&limits)`（いずれもResult<Option<usize>,ScreenError>）はFFTの参照で、完全Tab/Backtabではない。F6の定義順/bypass/continued/standard progressとSO開始+1（open除外）を実装。previousはFFTへcursor-1を渡す意味を安全なchecked/signed計算で表す。PSの直前SO再調整・mandatory/exit/selection・位置0のPS例外はこのAPIの効果に含めず、後続editingの責務とする。逆進のenabledは保持するNavigationState.cursor_progressを使い（欄から導出しない、D8）、現在欄がstandard list外ならその番号を0とする。incoming照合のtarget数値はNone/Sequentialとも0として扱う（D7）。eligible無しはNone。参照対象が範囲外となる不整合はerror
- `column_separators(row,&limits)->Result<Vec<usize>,ScreenError>`は0..colsの境界index。CSの各cell右端を出し、row先頭のcellが属性桁でなく前行末もCSなら左0を追加。重複無し。hiddenのCSもlayoutとして保持。実dot/line/pixel描画や色設定は後続UI

### 検索
- `find_text(query:&str, &limits)->Vec<TextMatch{start,end}>`。exact Unicode scalar比較、範囲は0起点物理startとexclusive end。空queryはerror。入力query byte→scalar count/出力量をpreflightし、KMP等の有界線形探索で重なる全matchを画面順に返す
- logical tokenは公開textと同じで、各scalarに物理spanを持たせる。Twoは2桁span、Trailはtokenを作らない。hiddenはspaceでありsecret queryは一致しない。画面末尾から先頭へ検索はwrapせず、行境界は線形に跨ぐ。Unicodeの途中unitへの一致は表現しない
- case-insensitive/label曖昧選択は今回APIに足さない。旧helperを表面だけ移すために作らず、後続の新UI/自動化要件で必要なら別の明示操作として設計する。現在のquery結果は文字列indexでなくphysical spanなので拡張時も変換が必要

### 静的入力規則と検算
- `check_character_rules(field, relative_slot, ch:char, form:CharacterForm, session_ccsid, sign_policy) -> Result<(),ScreenError>`。CharacterFormはSbcs/Dbcs/Unicode{columns:One|Two}。field UnicodeCCSIDの有無とformを整合させ、位置は表示範囲内。これはkeypressや配置の成功保証ではない
- bypassとIOはtyping規則で拒否。alpha/numeric/digitsはF9の実ACS char-kernelの数値rangesを固定し、JDK版/ACS jar/hashを記録する。非BMPはこの3分類には該当せず、他shiftはscalarとしてcodec可否を調べる。Rust Unicode版へ黙って置換しない
- signedはF10の位置/符号policyを適用（本体部はdigit/NUL、末尾は既定NUL、Allowではspace/minus/NUL）。trim/host現在文字免除/暗黙monocase変換はしない
- 非Unicode欄ではNoneはSbcsだけ、Only/PureはDbcsだけ、Either/OpenはSbcs/Dbcsを静的に許容する。Unicode欄ではUnicode formだけを受け、Only/Pureならcolumns Twoを要求し、None/Either/OpenではOne/Twoとも許容する（encodingと物理幅を混同しない）。eitherの現在mode切替・欄消去・SO/SI挿入/残り桁は後続。Dbcsはlower codecのencode_dbcs_charがSome、Sbcsは1scalarをstack UTF16へ渡しlower Codec::encodeの置換0かつ1byte、Unicodeは欄CCSIDのencode_ccsid_textをLineEnding::Lfで1charだけ使い置換0を要求する。field Unicodeとsession codepageを取り違えない。未知CCSID/置換は安全なtyped error
- Unicode formは宣言したcolumns分が表示範囲に入ることを検査。Dbcsも少なくとも2桁分が入ることを検査。ただしshift挿入・continuedへの分割・挿入/上書き・reserved sign位置など完全editingは行わない。変換出力は1scalar最大の小bufferのみで全入力をencoded列へ蓄積しない。UnicodeField.max_return_bytesは欄全体返却のmetadataとして保持し、この静的validatorでは総返却量やREAD生成を検査しない（D9）
- `self_check_host(bytes:&[u8], kind, &limits)->Result<bool,ScreenError>`はtrim無しのhost byteを受け、長さ1以上かつRawBytes/Work予算内（0はerror、DBCS欄では33を超えるため一律33上限を置かない、D5）。F11のnibble手順で検算し、総和は法内へ逐次還元してoverflowを避ける。1byteはtrue。signedの予約末尾はcallerが除外した範囲を渡す。これはString/JS unitの互換入口ではない

## ドメイン固有の考慮
属性色の例外以外はACS事実を優先。完全keyboardでなく参照/静的規則というscopeを明示する。実機F13は初期metadataだけで全画面/実編集の証拠へ広げない。原典code/commentはrepoへ入れず、実測数値と手順から独立に記述する。

## エラー処理 / 異常系
ScreenErrorはInvalidGeometry/InvalidPosition/InvalidAttribute/InvalidModel/InvalidQuery/InvalidField/Protected/KeyboardInput/CharacterClass/Encoding/DbcsRequired/InvalidChecksumInput/Limit{resource,limit}等の固定分類。本文・raw・query・動的エラー文字列を含めない。constructor/参照/検索は外部状態を変更せず、失敗時の部分snapshot/matchを返さない。limits/workもcall内で破棄する。no-op/既定値への未知入力fallbackを作らない。

## 受け入れ基準との対応
- AC1: 入力はF1–F3と新規user方針。typed model/constructorと旧shape無しの直接native試験で確認
- AC2: 入力はACS32属性/3分類ranges/FFT/DBCSの二run数値とF13接続直後buffer metadata（GDS受信未確認、D11）。実観測と情報保持例外/未確認をdocsへ対応付ける
- AC3: 入力はF3/F6–F8のgeometry/FFT/synthetic search目標、独立nativeの補助文字・overlap・hidden・継続桁ケース。純粋参照と完全dispatcherを分けて検証
- AC4: 入力はF9–F12のranges/署名数字72/保護IO3/検算1400と既存codec。明示位置/form/policyの静的規則をnative試験、補助文字/CCSID違いを直接試験
- AC5: 入力は不整合/過大/隠し/Debug/境界の合成native値。出力前の上限・失敗不変を試験し重要guardは変異で確認
- AC6: 入力は現在workspaceとnative scripts。両OS build/test/examples/compiled Nodeなしと必要native回帰、引継ぎdocsを確認
