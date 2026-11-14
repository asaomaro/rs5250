# 調査: SCS公開契約とACSの印刷経路

原版の公開面、ACS原典/合成2経路と既存実機spool、Nodeなしnative描画を確認した。未対応の全書式や紙の印刷結果は範囲を明示して残す。

## 調査の問い
- Q1: 原版decoderの公開入力とジョブ/断片/状態、全コマンドと異常/資源限界は何か
- Q2: ACSの既定JPS経路と原版の差を合成2経路/実機で確定できるか
- Q3: report-line/HTMLの文字表現・描画・操作の契約とNodeなし検証手段は何か

## 判明した事実
- F1: rootと内部調査担当が原版 `packages/scs/src/{index,scs,report-line,spool-html}.ts` を直読。公開面はScsDecoder/LogicalPage等、report-line5関数、renderSpoolHtmlとmeta/style。依存はbase/ebcdic。入口indexの「ebcdicのみ」は現package宣言と食い違う古い説明
- F2: `scs.ts::ScsDecoder` (:180〜217)は1ジョブ全バッファdecodeで、feed/finish/reset APIはない。decode間に残る可変状態はspccだけ。FF (:318〜342,445)はgrid/raw/shifts/decor/縦線と行桁を戻すがDBCS/倍率/字幅/spccは維持する。push側PrinterSession (:277〜295,342〜347)がrecord全結合して同じdecoderへ、pull側netprint-connection (:221〜290)は全結合後new decoderへ渡す。受信chunkごとdecodeは非互換。requirementsの「分割/終了/リセット」はこれらの境界確認で、存在しないAPIを新設する指示ではない
- F3: 原版 `scs.ts` のbyte分類/2B集合/len/EOF、raw/shifts/decorはsourceと既存testsで索引化した。class集合C1/C2/C6/C8/CA/D1/D2/D3/D4/FD/FE、未知2Bはwarn全文付きで2Bだけ捨て再解釈。SPCCはsigned i16/負値保持、SFSS len2は命令外byteをpeek、SSLDは途中CR+LF、SCDとDGLはsigned座標と字幅を使う。全EOF位置/全byte/連続decode/FF状態表をfixtureへ追加する必要がある
- F4: 原版のMAX_ROW/MAX_COL32767 (:150)はput/putWide/shift/addHの局所制限で、flushV (:346〜354)はrow上限を検査しない。内部担当のpure実行でDGL縦線→NL32768→clearからrows/lines/decor32769を観測。wide上書き時のrawGrid残留 (:288〜295)、通常倍幅字頭だけのmaxCol (:277)も内部担当が観測した。root再確認と安全なRust境界は未確定
- F5: report-line (:41〜139)はUTF16入力、for-of code point反復、可視化→幅→raw読み直しの順。displayableCharは先頭だけ検査して空/C0/DEL/C1/FFFDなら半角空白、他は入力全体を保持。rawは桁添字、wide2桁にはaltを適用しない。overGlyphViewも元の幅で判定。ruleLookはthin1px/0.75pt、bold2px/1.5pt、pair3px/0.75pt、pair+dottedはdotted
- F6: spool-html (:413〜478)は固定入力から決定的HTMLを作り、外部参照/JS/時計/乱数/保存処理はない。文字は5種escape、数値は無検証補間。空pagesは表示1×1だがmetaページ数0。rows0白紙は最大colsへ広げる。font/SO・SI/読みを初期checkedへ使い、themeは常に通常から。native input/label+CSS checkedだけで切替、print時は全ページと改ページ。原版testsは文字列比較でkeyboard/focus/nativeレイアウトは未実測
- F7: 原版HTMLのdecorHtml (:146)はoverGlyphView(g,alt)の単一og spanだけを作り、showSbcs時 (:417,446)は反対読みで固定される。一方ReportText.vue (:121)は現在選択のaltを使う。raw重ね字の切替差はrootの合成/DOM確認待ち。原版冒頭の「ボタンなし/ページ送りのみ」も現実装と違う古い説明
- F8: rootは実配布jarをscratchで展開しCFR0.152でPrintSCS5250JPS/PrintHostData/Printer/PD5250とJPSState/PrintableCharacters/ShiftIn/ShiftOut/GridLineを開いた。PrintSCS5250JPS constructor::scs_procは40〜FFを印字文字に分類し、processFormFeedは都度commandsをpageへ積む。closeはpending commandsをpageへ積まない。DBCS printableはCodePageで対を復号し補助対も生成する。独占表現は持ち帰らず、検証probeは自作する
- F9: root自作 `/tmp/ts5250-rust-acs-reference/ScsProbe.java` で実JPS parserと別JPSCommand→JPSState/BufferedImageの2経路を実行。cp37/jpsUse=trueのC1 FF C2は文字units[0041,0020,0042]、render X54/charAdvance18で3桁。C1 C2は2桁、HT挟みは3桁、BS挟みは2桁。原版はFFを無視して2桁。初回probeでjpsUse未指定だとCodePageが異なる変換経路に入りFFを00C9へ写したが、CodePage(Properties)::isJPSSessとPD5250の設定を直読して誤ったprobe条件と判定した。採用証拠はjpsUse=trueだけ。原版0xFF無視(:24,431)は「未確認」のまま残った過去判断であり、新証拠で疑う
- F10: UI規範はrootがW3C APGの[radio](https://www.w3.org/WAI/ARIA/apg/patterns/radio/)、[checkbox](https://www.w3.org/WAI/ARIA/apg/patterns/checkbox/)、[keyboard](https://www.w3.org/WAI/ARIA/apg/practices/keyboard-interface/)を直読。Tabで群間、矢印でradio群内、Spaceでcheckboxを切替え、フォーカスを可視化する。原版.tgはdisplay:noneではなく1px透明で、focus CSS/aria/tabindex追加はない。APGと原版の文字列だけではnative挙動を断定できず実ブラウザーで測る。Linuxにはgoogle-chromeとPython giがあり、Selenium/WebKitWebDriver/xdotoolは現環境に無い。Nodeなしの検証経路は調査中

- F11: rootも原版compiled pure関数でF4/F7を再実行。縦線→NL32768→clearはrows/lines/decor32769、C1 FF C2はcols2/AB。合成latin本文a/raw81と重ね字a/raw81のHTMLは本文にva=a/vb=ｱを持つがogはｱ一つのみ。別native WebKitGTKでも初期latin状態でog=ｱを観測し、原版の表示差を実行で確認した
- F12: rootが指定実機へ原版CommandConnectionの一覧→既存スプール1件をNetPrintConnectionでread-only取得。2回3589bytesがbyte一致、原版273設定のdecodeも同じ3ページ。実ACS parserはremaining0/completed3/commands291/printable units3147/pending1、別ACS Printable→BufferedImageも3ページ成功。本文/資格情報/スプール識別子を出力・追跡しない。実スプールのCCSIDを独立に取得した結果ではなく、明示273設定での観測である。ホスト資産の作成/削除/移動は行っていない
- F13: rootがPython giの実WebKitGTK4.1で原版合成HTMLを開いた。X11 XTestの実キーで、Space→theme checked/focus保持、Tab→g0、Right→g1 checked/focus、Tab→pg0、Right→pg1/表示page2を観測。DOMのkeydownは全件isTrusted=true。最初のGtk.test_widget_send_keyではDOMにキーが届かず状態も変わらなかったので計測器不成立と判定し、原版の欠陥と数えない。検証ハーネスはscript設定変更ではなく生成HTML自身はCSSのみ。native Windows/WebView2の第二経路は調査中

- F14: Windows実Tauri/WebView2を新規合成HTML root（空app markerを追記、表示CSS構造は不変）で起動。子PATHをNode無しにし、test限定のloopback CDPで操作。Space→theme、Tab→g0、Right→g1、Tab→pg0、Right→pg1/表示page2、全keydown isTrusted=trueを確認。初期og units[65393]でhost latinのa[97]ではない。2回取得し同じ状態列、Linux WebKitと一致。最初のPS console文字変換でogが置換表示になったため、2回目はunit配列へ切替えて真のDOM値を確認。プロトタイプは `/tmp/ts5250-scs-webview2-probe.ps1` / `ts5250-scs-native-probe.py`。製品ではremote debuggingを有効にしない
- F15: 数値HTML補間の候補としてrootが[ryu-js1.0.3のCargo](https://github.com/boa-dev/ryu-js/blob/v1.0.3/Cargo.toml)と[公式説明](https://docs.rs/ryu-js/1.0.3/ryu_js/)を確認。Apache-2.0 OR BSL-1.0、既定で必須依存なし、safe Buffer::formatがECMAScript形式を提供する。独立scratch crateをcompileし、NaN/±Inf/負0/指数閾値等12値+seed5250の4096bit列をNode String(number)と照合して4108/4108一致した。製品採用はdesignで決める
- F16: 原版SFSSの横2倍は通常gridに倍率を出さず位置だけ進める。rootもSFSS2→Aからcols1/lineA/decorなしを確認。内部担当がreport-line/HTML/ReportTextまで追跡し、倍幅字形や末尾占有を復元する情報が無いことを確認した（scs.ts:259〜298,stash、report-line.ts:62〜99、spool-html.ts:131〜153）。ACS JPSFontSizeScaling::processはwidth/heightをsetFontへ渡して字形も拡大する事実をroot直読した。これは新しく見つけた情報損失であり、過去の等幅近似をACSと同じとみなせない。新しい描画情報モデルと後続consumerの変更範囲をdesignで明示する必要がある

- F17: rootのACS実parser→別JPSState/BufferedImageでSFSS横2倍はadvance36（標準18）、横半分9。縦2倍はbaselineをfont-ascent規則で下げて拡大、半分はbaseline固定で縮小する。標準Aのink y12〜29、縦2倍18〜53、縦半分21〜29を同一条件で観測（font/描画条件を変えたpixel同一の主張ではない）。getStroke原典はthin0.75pt/bold1.5pt/dash7.2、pairは2本を2pt差で描き、縦線は行移動後にclear可能、同座標を重複除去することも直読した

- F18: 対抗レビューで印字履歴paintの追加を採用した。native SVG prototypeはsY>1のtext-top anchor+text-before-edge、sY<=1のbaseline anchor、外g scaleXYで字体の基準を保つ。WebKitでfill-box方式は約37px上へずれて不成立、SVG height0のx50%も0へ解決され不成立。height1em/width1chまたは2chのviewportとx50%で中央が成立し、Windows実WebView2でも同条件で左端/幅/基準点を確認した。紙のscroll extentは明示sheet280×110でscrollWidth280/clientHeight110となり、200×54のままではvisual glyphがclipされた。丸め/hinting差は約1px未満を観測し、pixel完全一致とは扱わない
- F19: rootのACS DBCS入力SO45/FF/C1/SI/FFはparserが2空ページ、別Printableも2ページ、remaining0。原版は後続制御をpairとして食う。TRN長4/body不足はACS remaining4で未適用。rootはprocessPrintableCharacters/checkLength/processTransparentを原典で確認した。新Rustの修正境界はD6
- F20: rootがACS設定930/KEY_JAPAN_KATAKANAでgetCodePage290とSO4579→機を確認。290と930、1027と939のSBCSは原版の全256byteで差0。SCS290のDBCSはD8で補完する。37のSO内では異なるSBCS pair3例がACSで全て同じU+000Eへ写り、273でも1例が同じ値になった。FFなしの尾はcompleted0/NO_SUCH_PAGE=1。D7の情報損失例外はこの観測とclose原典に基づく
- F21: 全ACS書式の移植をこのworkで確定したわけではない。未実装の書式命令は原版どおり同期消費する範囲を列挙し、SCS全規格/全プリンター/紙の再現とは分ける。ここで確認した0xFF/DBCS制御/290/SFSS/重ね字の既知差を未確認として戻さず設計へ反映する

- F22: rootがCodePage::fakeDisplayDBCharを開き、Japanの未定義U+FFFDをU+30FBにする事実を確認。実JPS930のSO C1C2 SI FFでもprintable units30FBを得た。1399のC1C2は別の有効字なので、未定義4041を原版codecとACS双方で別に確認して30FBを得た。D10でSCS表示fallbackを修正する
- F23: 対抗レビューのraw-only例をrootもpure実行。939/SFSS半幅/81はlines空、raw空、glyph a/raw129で、原版renderSpoolHtmlにreading checkboxは無かった。D11の全可視glyph判定が必要

## 影響範囲
新規Rust SCS、保存契約/原版専用採取器、NodeなしHTML操作検証、親T9/README/工程記録。既存base/EBCDICを直接利用し端末/hostserverと同位を保つ。

## 実現性 / リスク
文字表現はraw UTF16を失わず、論理ページの桁/optional/数値の意味を保持する必要がある。原版の未確認差や局所資源上限を無条件移植しない。実機/HTML操作とACSの追加観測は継続中。

## 実装アンカー
- A1: 原版 `packages/scs/src/scs.ts::ScsDecoder/decode/skip2b`、tests/scs.test.ts/scs-overlay.test.ts — 状態/全命令/出力
- A2: 原版 `packages/scs/src/report-line.ts` 全公開関数 — UTF16/幅/読み/装飾
- A3: 原版 `packages/scs/src/spool-html.ts::renderSpoolHtml/decorHtml/STYLE/TOGGLE_CSS`、test/spool-html.test.ts、web-ui ReportText.vue/PrinterPane.vue — 出力型/HTML/CSS操作
- A4: 既存 `crates/base/src/{log,width,evidence_fonts,whitespace}.rs`、`crates/ebcdic/src/` — 共有依存と生文字列
- A5: ACS PrintSCS5250JPS/PD5250/CodePage/JPSState/PrintableCharacters/Shift/GridLine — rootの原典/実行probe
- A6: 新規 `crates/scs/{Cargo.toml,src/lib.rs,src/model.rs,src/text.rs,src/budget.rs,src/decoder.rs,src/report_line.rs,src/spool_html.rs,assets/spool.css,tests/contracts.rs,examples/scs_html_fixture.rs}`、root Cargo.toml/lock — Rust公開model/純粋処理/renderer/Nodeなし検証用artifact
- A7: 新規 `reference/scs-oracle/generate.mjs`、`contracts/scs/{fixtures.json,README.md}` — 原版pure契約とtagged UTF16/非finite/optional、ACS修正scope
- A8: 新規 `scripts/scs-html-native.py` / `scripts/scs-html-native.ps1` と必要なhelperチェック、`.aidev/config.yml`、README/docs/reference/scs-compatibility.md/親tasks — 両OS実WebViewでの操作/描画/Nodeなし検証と記録

## 実装時の注意
原版の実採取binは識別子/実帳票の可能性があるため新リポジトリへコピーしない。通常試験は合成fixtureを使う。実機に触れる前に.env.verifyを読む（root読了、実library/deviceは未確定）。秘密ファイルは--env-file等で渡すのみ。

## designへの申し送り
原版stream APIの不存在、FF/decode状態差、raw/glyph/罫線とUTF16、paint拡張・資源上限・異常入力・known corrections、generatedHTMLのnative操作とlayout extentを具体化する。公開Rustの型境界とJS専用値、元の結果と修正後の契約を混ぜない。
