# レビュー記録

## タスク点検ログ
- [should] T1 round1: observeが戻り値のtag変換失敗まで原版例外として捕捉していた。callだけをtryしtaggedを捕捉外へ移した。Map戻りの採取器失敗と原版Errorを別に確認し、旧版へ戻す変異を検出・復旧。修正後の新規a/bはfixture全byteと同一。round2は0件 — 根拠: reference/scs-oracle/values.mjs::observe [conv:-]
- T1検証: decoder1653/report729/HTML50/primitives32、108指紋。作者の2snapshot/RLE完全等価/CLI7拒否/既存先不変/canary/計算中throw未出力に成功。rootも別a/b再採取・全指紋・全tag/bits/unit/object順序/RLE28箇所のlengthを検査。必須alt未指定をJS-onlyへ修正後に再採取した。4,265,296bytes、sha256 90a811b5589cebf58cac760172843b0d39c58afcefccb74100463059687ea8fe。rootのnative目標は37case236checksで別保存し、1399の未定義pairも別に確認。ACS/実機/両nativeの証拠を保存。未計画探索0

- T2独立点検round1は0件。公開model/raw UTF16/InvalidPaint/原因保持/checked予算を追加し、base空白集合はpublic化だけで不変。LinuxとWindowsそれぞれbase13/EBCDIC15/SCS5の33試験、両OSのscoped all-targets clippy、fmt成功。SCSの原版primitives32件を比較し、rootがUTF16 pair分断・paint倍率欠落・checked加算の飽和化の3変異を実際のassert失敗として検出、各sourceをbyte単位で復旧しSCS5試験を再実行。SCS直接normal依存はbase/ebcdic/ryu-js=1.0.3のみ。private text/budgetの未使用許可は後続consumer待ちに局所化。未計画探索0

- T3独立点検round1は0件。全typed原版1649件（original466/EOF1132/その他意図差51）を実行し、JS型外4件だけを明示除外。EOFはrootが実ACS別起動2回で境界とSPCCを採取し、全確定prefix/次job sentinelと独立期待値を照合。別の修正39件262checksも成功。root事前照合でSFSS len2縦peek、trim前課金、複合予算前の行確保を是正し、それぞれ独立入力/試験を追加した（D16〜D18）。Linux/Windows各41試験、両OS scoped all-targets clippy、fmt、example build成功。Linux compiled SCS2 binary/13試験とCLIの正常2種/引数異常6種/64MiB超拒否をNodeなしPATHで確認。DBCS制御消費・len2誤縦peek・paint倍率欠落・部分TRN適用・重なり無視・trim前課金・preflight除去の7変異は全てassert失敗で検出しbyte復旧。最後の変異で最初のselectorが0試験を選んだ実行は検出に数えず、実在する正確な試験名に直して失敗を確認した。復旧後SCS13試験/fmt/clippy成功。初版の実機read-only二重取得では3589bytes/3pagesが原版全legacy投影と一致し、ACS3pages/remaining0を確認（最終T8で凍結後を再確認）。未計画探索0

- T4独立点検round1は0件。原版report全691件（display17/segments567/lineHasAlt34/overGlyph67/rule6）をraw UTF16/optional/IEEE754 bitsで再生し、JS型外38件は明示除外。NaN payload/負0等のscale全67件とbits専用5件をJSON numberへ丸めず比較。line_has_altは原版型どおりreading必須（D19）。paintはstream columnsで読み/幅を決め、Sbcs1+UnicodewideとDbcs2+ASCIIの独立反例を検証。Linux/Windows各44試験、両OS scoped all-targets clippy、fmt成功。rootの先頭字だけ返して尾欠落・全角を1桁前進・scaleへ+0して負0喪失・paintへUnicode幅を流用の4変異をassert失敗として検出し全byte復旧。復旧後SCS16試験/fmt/clippy成功。未計画探索0

- T5独立点検round1は0件。HTML全45件（original38/意図差7）をraw UTF16の全体で照合し、分けたCSS旧全rule/layout/glyph内容/2ch箱/reading初期値を独立assert。JS型外5件は明示除外。新paint単独描画/検索本文/raw-only読み/escape/孤立unit/InvalidPaint/各HTML累積予算/clone前のexact出力量検査を追加。Linux/Windows各49試験、両OS scoped all-targets clippy、fmt、examples build成功。rootのescape除去・旧glyph併描・raw-only paint非露出・SVG高さ0・focus fallback除去・paint右端無視・mark課金除去・row課金除去・本文preflight除去の9変異をassert失敗で検出し全byte復旧、復旧後SCS21試験/fmt/clippy成功。compiled4 binary/21試験、HTML2生成の全byte一致と引数異常4件をNode無しPATHでroot再確認。生成final artifactは実GTK13状態（全7font/reading/page）と実WindowsTauri/WebView2の6状態（font0/1/theme/page）でtrusted key/identity/SVG中心/紙内bounds/可視focus枠を確認。GTKでwindow自体がblurした1測定は不成立として除外し、window present/focusとdocument.hasFocusの開始gate＋各状態focus検査で再測定した。T6の正式paired probe/追加legacy・raw-only単独case/全Winfont/printは未完了のまま。原典追加照合で縦倍率と行送りの独立も確認（D21）。未計画探索はT5のreport_line対象漏れと改行クラス追加の2件、work累計2（D20/D21）

- T6独立点検round1/round2とも0件。Linux/Windowsは共有JSの同じ3case（main28/raw-legacy21/raw-paint22、各71step）を実WebViewで成功。各readingで全7font候補、実key/click/horizontal wheel、checkedだけでなくfont/theme/SO・SI実style、可視focus枠、identity/hasFocus、旧wide箱clip、paint座標/倍率/中心/scroll領域/sheet実extent、raw-only操作、白紙、selection文字列、print CSSのcomputed全ページ/区切りを検証。OSclipboard/OS印刷/PDFとは主張しない。GTK標準userSelectが未実装でwebkitUserSelect=noneとなる事実をrootが切り分け、両guardを共通fallbackへ修正。Windows PS5.1補助検査/期限付きfakeCDP/子env・親env不変/early cleanup成功。native SVG倍率・focus枠・reading部品破損と、正しいchecked状態を持つ偽DOM keyの4変異を実native assertionで拒否。Windows SECRET除去欠落も補助assertionで拒否しbyte復旧、通常検査再成功。初回negative出力のUTF8 decode失敗は検出に数えずbyte captureで再確認。workspace build成功、aidev smokeは最初に連続起動後のdocument_focusを正しく失敗し、開始前限定click/raise補強後に既存5+SCS3caseの2commandが成功（D27、source変更をround2で再点検）。例示3fixtureの決定性/default/異常時未出力、Node無し生成、SCS21試験/fmt/clippyも成功。追加の有効SBCS幅差はD26/T6-1として未完了を保持。未計画探索work累計3

- T6-1独立点検round1は0件。CCSID37/B5×200の有効ジョブからcols200/§200/200印字を確認し、透明本文のflowを制限。root実GTKのbefore/afterでsheet scroll3200→1626/paper3226→1652、line17.546875/SVG行内Y13/textY1/glyph200/selection200を不変確認。修正前の新caseは既存71step後にsemantic_sheet_overflowで失敗し、修正後は両OSで4case/84step（新case13step・1reading×7font、旧3caseは各2reading維持）を成功。幅制約だけを除いた生成artifactも同じnative assertionで再拒否し、sourceを変更せず回帰感度を確認した。Linuxの1runはWindows CLIと重なる条件で途中document_focusを失い不成立として除外、因果を断定せず完全直列で再実行し84step成功。Linux/Windows各50試験、fmt/clippy/examples build/pycompile/PShelper検査、workspace build、aidev smokeの既存5+SCS4caseも成功。本文のコピー検査はDOM SelectionでありOSclipboardとは呼ばない。外部APIと本文UTF16/印字座標は不変、未計画探索work累計3

- T7独立点検round1は0件。公開API/UTF16・全コマンドの解釈と同期消費・予算・修正差・再採取を文書化。108出所指紋と契約件数、46ローカルリンクとMarkdown構造を照合し、diff check成功。両OS4case/84stepの意味をDOM Selection/print CSSと限定し、macOS/OS印刷/IME/アプリ結線を未確認へ残す。親T9-4を未チェックで追加し、最終T8/test/review/deliver待ちと同期。examples buildと両GUI直列の前提をAGENTSへ反映。未計画探索work累計3

- [should] cross round1: 両native wrapperとshared JSが4case集合を別々に列挙し、片側loopからcaseを落としてもそのwrapperが成功できた。T7-1を追加して共有manifestと完全集合・期待step検証へ集約する — 根拠: scripts/scs-html-native.py::main、scripts/scs-html-native.ps1::実行loop、scripts/scs-html-native-probe.js::initialize （移行元 .aidev/conventions/paired-artifact-sync.md の共有規則。移行先の登録idは無い） [conv:-]

- T7-1独立点検round1は0件。単一case manifestを両wrapper/JSが読み、初期plan/summary/最終集合で期待stepと順序を検査。PS5.1 helperとPython純粋検査が不正shape/重複/空/非整数/省略結果を拒否しimmutable snapshotを確認。両native4case/84step再成功。rootが一時wrapperのloopだけから先頭caseを省く変異を実GTKで実行し、残3caseの成功後でもcase_coverageでexit1になることを確認した。製品source/HTMLは不変、diff check成功。未計画探索work累計3

- cross round2は0件。T7-1の共有manifestからの実行と全結果検証で前指摘の片側脱落を解消したことを独立確認。codingの9タスクを承認し、T8をtest工程で消化する。未計画探索累計3

## 最終レビュー round1
- must: 0 / should: 0 / nit: 0。独立したコード点検は `719c9a4..c5cc5e8` とrequirements/design/decisions/test-resultを照合し、新しい正確性・保守性・内部契約の欠陥なし
- rootの要件適合: coverage AC11/11/design11/11/tasks11/11、gap0。全job/状態/EOF、UTF16/optional、独立paint、report/HTML、typed異常/累積予算、Nodeなし/両OS/実機read-onlyの証拠が各ACへ対応。T6-1/T7-1を追加したがAC欠落なし
- rootの価値適合: 利用者がNodeなしで全ジョブSCSを論理ページ/自己完結帳票へ変換でき、後続が同一model/libraryを使える。未結線hostserver/PrinterSession/UI、OS印刷/IMEや全移行の完了へ拡張していない
- rootの規約適合: 原版を変更せず、共有幅/空白/fontを所有元から利用。ログstdout汚染なし、WarningSinkは既定無出力、秘密/実機識別子/本文/IBM独占表現を追跡しない。両OS集合は共通manifestへ修正済み
- rootの原典確認: scratchのPrintSCS5250JPS::processSetFontSizeScaling/processSetPresentationControlCharacter、JPSState::getLineAdvance/setFontを生テキストで再読。SFSS len2横peekと縦reset、len3縦peek、SPCC値と倍率/行送りの独立がD17/D21および実装/合成・実ACS観測と整合する。新しい原典表現は転記しない
- 既存のタスク点検指摘とcross指摘はcodingで修正済みで、review指摘数へ重ねない。T8最終試験に未解決失敗なし。人間のPRレビューは未実施
- レビュー補助は作成する。35製品/契約/検証ファイルの差分と、job/FF/印字履歴/UTF16/予算/描画の非自明な境界を把握するため
