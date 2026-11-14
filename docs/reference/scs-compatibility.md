# SCSの公開範囲と互換性

`ts5250-scs`は全ジョブのSCSから論理ページを作り、report-line処理と自己完結帳票HTMLを提供します。実行時の直接依存は`ts5250-base`・`ts5250-ebcdic`・`ryu-js =1.0.3`です。`serde_json`はdev依存で、通常のlibrary/build/testはNode.js・原版・ACSを起動しません。

この文書はnative-scsのT7時点の実装・タスク検証範囲です。workの最終T8/test/review/deliverと、親のSCS完了判定は[作業計画](../../.aidev/works/20261114-native-scs/tasks.md)・[レビュー記録](../../.aidev/works/20261114-native-scs/review.md)で管理します。移行全体の完了を示しません。

## APIと文字表現

公開入口は[lib.rs](../../crates/scs/src/lib.rs)、modelの所有元は[model.rs](../../crates/scs/src/model.rs)です。

| API | 意味 |
|---|---|
| `ScsDecoder::new(ccsid)` / `with_limits(ccsid, limits)` | codecと任意の資源予算を確定する |
| `set_warning_sink(Option<Arc<WarningSink>>)` | 未知2Bの警告先。未設定は無出力、callbackのpanicは伝播 |
| `decode(&mut self, &[u8]) -> Result<Vec<LogicalPage>, ScsError>` | 1ジョブの全bufferを復号する |
| `report_line_segs` / `line_has_alt` | 本文の桁とraw byteから表示区間・読み差を調べる |
| `displayable_char` / `over_glyph_view` / `rule_look` | 可視字・旧glyphの表示・罫線の見せ方 |
| `model::paint_extent` | paintを検証し、本文とは別の右端と行ごとの縦倍率を返す |
| `render_spool_html` / `render_spool_html_with_limits` | raw UTF16 HTMLを返す。ファイル/印刷先は所有しない |

文字列は`Vec<u16>`です。孤立surrogateを暗黙に修復しません。HTMLをUTF8へ保存する段でUSV置換を許す場合だけ、呼出側が`String::from_utf16_lossy`を明示選択します。付属HTML exampleはその保存境界だけで置換します。

`line_has_alt`の`SbcsReading`は必須です。`report_line_segs`と`over_glyph_view`の`Option<SbcsReading>::None`は読み替えなしを表します。JSで必須引数へundefinedを渡す呼出しをRustの通常APIへ混ぜません。legacy glyphのscaleはNaN payload・負0を含むf64 bitsを保持します。Rust整数型に無いJS数値、宣言外shape、TSの外部提供形態は保存観測として残し、親T13のFFI境界で扱います。legacy装飾のf64はNaN/Infinity/負数もECMAScriptの数値表記でHTMLへ渡します。新paintの有限・非負制約とは別の境界です。

`SpoolHtmlMeta`の`captured_at/session_id/host/spool_id/title/note`はそれぞれ`Option<Vec<u16>>`です。titleのNoneだけが既定の「5250 スプール」になり、空titleは保持します。他のmetadataはNone/空なら表示しません。

`SpoolHtmlStyle`は`shift_marks`（None/Dim/Strong、未指定は非表示）、`sbcs`（hostと任意のinitial reading）、`font`（UTF16の候補ID）を持ちます。初期themeは通常、初期readingはhost、初期fontは先頭候補です。未知/非整形式font IDは先頭候補へ戻し、修復して別の既知IDへ合わせません。表示設定は即時切替で保存しません。

## ジョブ・ページ・model

受信chunkを毎回decodeするAPIではありません。原版と同じく、呼出側がレコードを結合し、Job Complete/CLEAR等のジョブ境界で全bufferを渡します。Rustのhostserver/PrinterSessionとの接続は後続です。

| 状態 | 次の`decode` | `FF (0x0C)` |
|---|---|---|
| SPCC | 維持。instance既定1 | 維持 |
| DBCSモード、SFSS横/縦倍率、SCD字幅 | 初期化 | 維持 |
| 行/桁、grid/raw/shifts/decor/paint、pending縦線 | 初期化 | pageを閉じて初期化 |
| 資源counter | 新しいjobで初期化 | 維持 |

空入力はページなし、FFは空でも1ページを作ります。SO/SI・移動だけでは末尾ページを作りません。最後のFF後/FFなしの処理済み本文は保持します。失敗やcallback panicの前に適用済みのSPCCはロールバックしません。

`LogicalPage`の`rows/cols/lines`は本文の格子です。行末はECMAScript空白でtrimし、`cols`やraw長から文字列長を推測しません。`raw/shifts/decor/paint`はOptionで、未指定と空配列を区別します。decoderはraw/shiftsを常にSome、decor/paintは必要なときだけSomeにします。rawはSBCS byte、shiftsはSO/SI位置です。配列添字は0起点、`ShiftMark.col`は1起点、glyph/罫線のx座標は0起点です。

paintは倍率・半桁・重ね印字・Unicode幅とstream占有幅の差を持つ行の全印字履歴です。SBCS1/DBCS2の基礎幅、横/縦倍率、縦起点、各glyph自身のrawを保持します。原版のwide上書きで残る古いrawはlegacy契約として残しますが、paintへ再利用しません。wide継続桁への再印字も履歴から描きます。

paint行の字形は順序付きSVGだけで描き、旧decor glyphを重ねて二重描画しません。本文は透明な検索/選択用として残します。透明本文の幅をsheet内へ制限し、有効なCCSID37/B5×200で余分なscroll領域が生じる差を修正しました。paintなしの旧ページは従来経路で描きます。paintの描画extentは本文colsと別で、32767へ切り詰めません。新paintの位置・1 codepoint/孤立unit・row対応・raw/columns・縦起点の不整合は`InvalidPaint`です。

## コマンドの対応範囲

[decoder.rs](../../crates/scs/src/decoder.rs)に判断を集約しています。

| 入力 | 解釈する内容 |
|---|---|
| CR、NL/IRS、LF/VT、FF | 行頭/改行/改ページ。LF/VTは桁を維持 |
| HT | 現倍率で1文字ぶん位置を進める。tab stopは使わない |
| PP | 相対下・絶対水平/垂直・相対右。未知副機能は無操作 |
| SO/SI、SPCC | DBCS切替と0/1/2桁のshift位置。冗長shiftも処理 |
| TRN / ATRN | TRNは0x40を空白の進み、他を`-`として扱う。ATRNは同期消費のみ |
| SFSS | 横/縦0.5・1・2倍の字形と横の進み。行送り格子は変えない |
| SSLD | 有効値を行途中で受けたとき先にCR+LF。物理行間の再現ではない |
| SCD / DGL | 字幅によるsigned罫線座標、横/縦/二重/点線、縦線の遅延flush |

BS、NUL群、その他の未定義単byte制御は無操作です。SA/GE/VCSは必要byteを消費するだけで、属性・グラフィック・チャネルを描画しません。既知2BクラスはC1/C2/C6/C8/CA/D1/D2/D3/D4/FD/FEです。上記SPCC/SFSS/SSLD/SCD/DGL以外の書式副命令は長さによる同期消費であり、SHF/SVF・属性・フォント/コードグループ選択・下線等の全書式対応とは主張しません。2B FEの代替字定義も未実装なのでTRNの代替文字を変更しません。

未知2Bは警告して0x2Bだけを捨て、class byteから再解釈します。既知命令の不完全尾は途中適用せず既処理本文を保持して終了します。

## 意図した原版との差

根拠は[判断記録](../../.aidev/works/20261114-native-scs/decisions.md)と[ACS数値証拠](../../.aidev/works/20261114-native-scs/acs-evidence.json)です。

| 判断 | Rustでの意味 |
|---|---|
| D4 | SBCSの**0xFF byte**を空白1桁として保持。FF制御0x0Cとは別 |
| D6 | DBCSの後続が制御なら未完成leadだけを捨て、制御を次に解釈。不完全命令を部分適用しない |
| D7 | ACSが捨てる末尾本文を保持。純SBCSでSO/SI内の別々の文字を同じ制御字へ潰さない |
| D8 | SCSの290でSBCS290＋DBCS930を使う。一般EBCDIC codec290自体は変えない |
| D10 | 完全な未定義日本語DBCS pairのU+FFFDを表示用U+30FBへ写す。一般codec自体は変えない |
| D17 | SFSS len2は横peekだけで縦をNormalへ戻す。len3は縦peek、len4は両byteを消費 |
| D3/D9/D14 | 原版が失う倍率・重ね字・継続桁上書きをpaintへ保持。縦拡大はfont-top、それ以外はbaseline |
| D5/D11 | legacy glyph/paintのraw-only読み差も操作を露出し、本文と同じ選択へ追従 |
| D22/D27 | radio矢印後のfocus枠へ`:focus` fallback。GTK開始前だけnative activateを補強 |
| D26/D28 | 透明本文の幅を制限し、文字/選択値・印字位置・行baselineを保持 |

旧wide overlayの箱も基礎2chとし、scaleを箱幅へ二重適用するclip差を修正しています。

対応CCSIDは37/273/290/1027/930/939/1399とalias 5026→930、5035/931→939です。37/273/1027は純SBCSとしてSO/SIを印字しません。1027やaliasの全ACS UI設定を検証した意味ではありません。300/16684等へ純DBCS factoryを自動選択せず、未対応時は元のCodecErrorを原因として保持します。

## 資源予算

`ScsLimits`の既定と単位は次のとおりです。decoderは1decode全ページ、HTMLは独立した1render全ページの累積です。ゼロ予算も有効で、FF/pageごとには戻しません。

| field | 既定 | 課金単位 |
|---|---:|---|
| `max_input_bytes` | 67,108,864 | decoder入力byte |
| `max_pages` | 4,096 | 出力/描画page。HTML空入力の表示placeholderも1枚 |
| `max_materialized_cells` | 4,194,304 | decoderの新規grid cell。空白・継続を含む |
| `max_recorded_glyphs` | 1,048,576 | decoderの全内部印字履歴。HTMLでは採用paint/fallback glyph |
| `max_decor_records` | 1,048,576 | decoderの各mark/旧glyph/H/VRule/新RowDecor/pending縦線。HTMLは与えたmark/RowDecor/旧glyph/H/VRule |
| `max_row_slots` | 262,144 | decoderのpage内必要行extent増分。HTMLはpageごとのlines/raw/shifts/decor/paintのVec長の最大 |
| `max_output_text_units` | 16,777,216 | decoderのtrim後lines・legacy glyph・公開paintのUTF16 unit数 |
| `max_html_units` | 33,554,432 | HTML全体のUTF16 unit数。escape/数値/CSSも含む |

HTMLではdecoderのinput/cell/output-text予算を流用しません。materializeする行/桁の固定上限は32767で、callerが予算を増やしても固定上限は変えません。無確保の範囲外移動や印字無視は原版の意味を保ち、縦線等の実体化は確保前に拒否します。

checked加算/乗算と複合予算検査を確保前に行い、超過は`LimitExceeded { resource, limit }`です。部分ページ列を成功として返さず、limitは設定値または固定行上限です。巨大unknown fontは候補とのunit比較で判定し、巨大legacy glyphは借用、本文はexact出力量の先行検査を使います。

## 検証と実行

契約データの出所・再採取は[contracts/scs](../../contracts/scs/README.md)を参照してください。

```sh
cargo test -p ts5250-scs --offline --locked
cargo build --workspace --locked
cargo build -p ts5250-scs --examples --offline --locked
/usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
```

`cargo build --workspace`だけではexamplesを作りません。aidev smokeもworkspaceとexamplesの両方をbuildしてから実行します。既存5起動/終了caseとSCS nativeの2コマンドは[config](../../.aidev/config.yml)で直列実行します。

Linux nativeはsystem `/usr/bin/python3`、giのGTK3/WebKit2 4.1、X11/Xtst、利用可能なDISPLAYを必要とします。このSCS wrapperはXTest経路なのでWaylandだけでは足りません。両OSのwrapperはbuild/installを行わず、既存の依存とcompiled binaryを使います。子環境はGUI変数だけとNodeなしPATHへ限定し、ephemeral WebContext/所有XDG領域を使います。依存・display・document.hasFocusの失敗は失敗であり、skip/passへ変更しません。

WindowsではWindows用Rust/MSVCからworkspaceとexamplesをbuildします。既存の専用cacheを使う場合は[Windows検証手順](windows-native-verification.md)の`--target-dir`をexamples buildにも指定してください。

```powershell
cargo build --workspace --locked
cargo build -p ts5250-scs --examples --locked
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/scs-html-native-checks.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/scs-html-native.ps1 -BinaryRoot .\target\debug
```

`-BinaryRoot`はWindows用`ts5250-desktop.exe`のあるdebug領域です。`-FixtureBinary`は省略時にその下の`examples\scs_html_fixture.exe`を使い、別のbuild領域なら明示できます。WebView2のdebuggingは検証用子だけのloopback CDPです。製品既定で有効にしません。

両OSのGUI検証は直列に行ってください。Windows core CLIとの並行時にLinuxがfocusを失った観測は除外していますが、因果関係を確定した記録ではありません。wrapperの開始前activateはsetup、検証するキー/click/wheelはtrusted native操作で、文書identityとfocusを各stepで検査します。

### native確認の範囲

[描画証拠](../../.aidev/works/20261114-native-scs/render-evidence.json)に実WebKitGTKと実Tauri/WebView2の結果を保存しています。

| 合成case | step/OS | 読み・font候補 |
|---|---:|---|
| main | 28 | 2読みに各7候補、legacy/paint混在・白紙 |
| raw-legacy | 21 | 2読みに各7候補、本文空・旧raw glyphのみ |
| raw-paint | 22 | 2読みに各7候補、本文空・遠方paintと縦倍率 |
| width-mismatch | 13 | SBCS37の1読み・7候補、200字の幅差 |

ケース集合と期待step数は共有[manifest](../../scripts/scs-html-native-cases.json)を両wrapperとprobeから読み、初期計画・各summary・結果の完全集合を照合します。

計84step/OSで、選択状態だけでなく実描画、glyph位置/倍率/中心/scroll領域、focus枠、読み替え、native wheel/click/キーを検査しています。「7候補」はCSSの選択候補であり、7書体すべてのインストールやfont間pixel一致を意味しません。

選択文字列はDOM Selectionの値を確認し、OS clipboardは触っていません。printは実stylesheetのprint mediaを検証時だけCSSOMで有効化して、全ページ表示・区切り・header非表示と復元を確認したものです。物理印刷・PDF生成の検証ではありません。

### 合成example

```sh
target/debug/examples/scs_html_fixture /tmp/scs-main.html
target/debug/examples/scs_html_fixture /tmp/scs-width.html width-mismatch
printf '\301\014' | target/debug/examples/scs_decode_probe 37
```

HTML exampleは出力pathと任意の固定名`main/raw-legacy/raw-paint/width-mismatch`を受けます。既定はmainです。stdin probeは数値CCSIDと最大64MiB+1の読込で、全ページのraw UTF16 JSONをstdoutへ返す検証用入口です。信頼されたpipeだけで使い、実帳票をCIログへ流したり保存したりしないでください。

## 後続と未確認

既存スプールの2回read-only取得はbyte一致し、明示273設定で原版/Rustのlegacy投影3ページが一致しました。ただしスプール自体のCCSIDを独立取得した記録ではなく、Rust試験からホスト接続を行う経路でもありません。[実機数値証拠](../../.aidev/works/20261114-native-scs/live-evidence.json)は本文・識別子を保存していません。凍結後の再比較は最終T8の確認事項です。結果はwork記録で管理します。

全ACS書式・全設定・実紙、OS clipboard、IME、macOS実機、未結線のhostserver/PrinterSession/PDF/UIは完了範囲に含めません。[親計画](../../.aidev/works/20261114-rust-webview-migration/tasks.md)のT9-4/T9を、この文書だけで完了にしません。後続担当はT7（データ/秘密/storage移行）、T10（TN5250）、T11（hostserver）、T12（TN3270/VT）、T13（全API・認可・frontend/FFI・frontend buildのNode排除）、T5（IME/印刷等のOS操作）、T6（最終資源計測/長時間運転）、T14（配布）です。各項目の最新状態は親計画を参照してください。
