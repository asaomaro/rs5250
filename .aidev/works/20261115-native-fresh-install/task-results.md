# タスク検証記録

## T1: native base（2026-11-15）
- Linux root追試: cargo test -p ts5250-base -p ts5250-scs --all-targets --offline --locked、base12/SCS23、fail0。SCS examples事前build済
- Windows MSVC/WebView2環境（GUIは未実行）: base12/SCS23、fail0。各package all-targets locked/offline test、SCS examples build、base/SCS clippy -D warningsは全てexit0。driverはscratch `/tmp/ts5250-fresh-{base,scs-paired}-windows.py`、Windows cacheログfresh-base-*/fresh-scs-paired-*
- Linux fmt/base+SCS clippyもexit0。変異3種（byte offsetをchar count化、要約上限+1、旧sink Dropをwrite lock内へ戻す）を試験が検出し、byte完全復旧後に上記最終試験成功。ログharness1件は期限付きchildで5scenarioを実行し、cargo件数とは別に扱う
- 独立taskcheck T1 round1: CHECK ok/FINDINGS0。rootはSCS trimの古い説明だけを実装に合わせて補正（コード振る舞いの追加変更無し）
- 旧fixture include/tag reader/log live helperをbase通常試験から撤去し、未使用serde_json dev-depを除去。T1で旧SCS glyph/その他corpusは変更せずT4へ残す
- 全体のGUI/compiled Nodeなし/実機/AC合格ではない。最終T6で全体検証、後続workでscreen等を実装する

## T2: native文字コードと保存用String API（2026-11-15）
- Linux/Windows MSVC: ebcdic all-targets13件、fail0、両OS clippy -D warningsもexit0。最終保存APIはCcsidText.text=String、encode text=&str。旧unit保存入口/DecodeOnly/WHATWG adapter無し
- Linuxの関連consumer: examples事前build後ebcdic13/SCS23/TN74、合計110件fail0。rawログ `/tmp/ts5250-fresh-T2-linux-tests.log`。Windows scoped driver `/tmp/ts5250-fresh-ebcdic-windows.py`、cache fresh-ebcdic-{test,clippy}.log
- rootによる公開UCM/実ICU/実ACS照合は `charset-evidence.json` とresearch F4–F7。最終String版で819/932/943の全single/pair65792列＋有効BMP63488文字を各2run、独立数値目標と差0。BMP surrogate2048slotはString型で表現不能でありencode呼出し数に混ぜない
- 943実ICU74.2とのdecode差0。encode差66は全てICU空出力対native明示FCFC置換/count1というD6方針。819は実ACS converter/JDKの全256byte identityを2run確認。932の実ホスト/ACS経由は未確認、公開UCMとの数値照合である
- 生成はhash固定のpublic UCMからPythonのみ、2回の全出力byte一致。改変inputは出力作成前に拒否、既存outputは上書きせず拒否。数値dataとUnicode/IBM noticeのみ同梱、vendor code/UCM原文は同梱しない
- 最終形の変異3種（819を旧Windows1252へ戻す、末尾DBCS byte黙殺、MBCS未定義文字の出力黙殺）を実assertionが検出、全sourceをbyte完全復旧して最終13件再pass。D7前のlossy-unit変異は最終形の件数に含めない
- taskcheck round1/round2とも独立CHECK ok/FINDINGS0。第二roundはString APIへの規則変更を再点検したもの
- encoding_rsと不要な三つのtransitive entryをlockから撤去。旧819生成表も撤去。全体GUI/実機機能の合格はまだ主張せずT6/後続workへ

## T3: native TN wire（2026-11-15）
- Linux/Windows: examples事前build＋all-targets67件fail0（unit2/device6/engine-safety14/ENV12/foundation5/protocol5/startup-NVT4/telnet8/compiled-probe10/example1）。両OS clippy -D warnings/fmtも成功。Windows driver `/tmp/ts5250-fresh-tn-windows.py`、cache fresh-tn-wire-*。
- 旧source fixture/tag/RLE/Promise観測点/旧API完全inventory依存をnormal testsから撤去。独立option3070/frame265/SB256/NVT3072とdevice/ENV/Unicode/auth/mode/各cut/budget/lifetimeのdomain検査は保持。これらのvector件数をcargo試験件数へ足さない
- rootはACS AutoDeviceName/実NVTの固定名を二経路×5反復×別JVM2runで観測し、全不変を確認。新compiled wire_probeをNode無しPATHで実行し、3名各5応答がその実ACS生成frameと同一、生成前getter None、旧option/auth種別がstdout無しで拒否されることを確認。根拠wire-cleanup-evidence.json、scratch `/tmp/ts5250-fresh-T3-probe.py`
- 変異4種（u16 partial advance、固定suffix付加、初期getterへのconfigured fallback、旧平文alias受付）を試験が検出し全source byte復旧、example再build後に最終67件pass。独立taskcheck T3 round1はCHECK ok/FINDINGS0
- can_retry照会はbool、実named constants/domain lists保持、比較専用NumericExport/EXPORTS撤去、不要ryu-js/sha2 crate依存除去。SCSにryu-js、desktop依存にsha2があるためlock全体から消えたとは主張しない
- ACSに明示cleartext自体が無いとは主張せずD8に採否を記録。実socket/host認証/Session/UIはこのtaskでは未検証

## T4: native SCS（2026-11-15）
- Linux/Windows MSVC: examples build、all-targets19件（unit3/decoder7/HTML7/report2）、fail0。両OS clippy -D warnings、Linux workspace fmt成功。通常試験から旧glyph/tag/JS表記の照合を撤去、独立command247/EOF1132の意味目標を保持（vector数をcargo件数へ足さない）
- LogicalPage.linesとHTMLはString、paint textはchar、公開rawはsemantic scalar対応。OverGlyph/decor.glyphs/旧描画fallback/GlyphView/RuleLook.pt/ryu-jsを撤去。private grid、全印字history、optional paint、SBCS raw、符号付き分数罫線、有限値/累積UTF8予算は維持
- rootの別compiled実関数probeで37/939/1399の読替えを再現し修正後2run一致。scs-reading-evidence.json参照。1399の初期期待でSO/SI空白を落とした誤りは最終目標で訂正。930 B5の幅推測も採用せず、全byte確認のA0/A1を境界試験へ使用
- native GUI最終: Linux GTK/WebKitとWindows WebView2で各4case/85step pass。Unicode補助文字・読替えの可視/selection・7font・paint位置/scale/起点・h/v罫線・print CSS・空ページ・trusted入力/document focusを検査。Windows helperもpass。Linuxはuserspace Xvfb専用X11（Ubuntu xvfb 2:21.1.12-1ubuntu1.9、sudo/system install無し）であり、共有WSLg desktopの合格へ読み替えない
- 途中失敗も保持: WebKitの罫線copy guard不備をwebkit prefixで修正。共有WSLgはfocus不成立で2run失敗、専用X11へ切替。Windows initial-input guardは1run介入検知でabort、guardを変更せず再実行。WebView2 DPR1.5で3px doubleのcomputed幅2.66667を実測し、authored幅厳密＋1device pixel未満の丸め検査へ変更。最終両engine再pass
- core変異は7種（raw消去/history/preflight/finite/UTF8/fraction/escape）とraw対応修正4種を検出してbyte復旧。初期preflight変異は単一runで生存したため多数segmentケースを追加して検出、最終試験を再pass。独立taskcheck round1 nit1（signedの責務doc）修正、round2 CHECK ok/FINDINGS0
- 実ホスト接続、OS clipboard、紙/PDF実出力、IME、アプリ本体へのスプール結線は未確認。後続native機能検証へ残す

## T5: 新規画面とnative起動境界（2026-11-15）
- 稼働する旧Vue bootstrap API四本と旧WS型witnessを撤去。healthzはstatusのみ、旧/api/*は404、WS/MCP入口は501。旧Vue div#app資産判定をUTF8/doctype入口検査へ替え、Windows SCS wrapperのmarker追記も除去
- repo内web/のHTML/CSS/JSでhealth・準備案内・system/light/darkを表示。fake端末操作や旧storage import無し。desktop/readiness/両OSlauncher/helperをfoundation/health/noticeVisibleへ同期。通常build/run/testが旧repo distへ依存しない
- Linux server/desktop14試験、Windows13試験pass（差1はUnix限定symlink/special file検査）。両OSbuild/clippy、fmt成功。途中clippyのsingleton health loop指摘を素直な単一assertへ修正して再pass。Python固定event/資産抽出helperとWindows launcher/SCS両helperもpass
- 最終native GUI: Linux専用Xvfbでlauncher5scenarioとSCS4case85step、Windows実WebView2でlauncher5scenarioとSCS4case85step全pass。Windows standalone停止はforcedで、GUI四種normal。Linuxはsignal-exit/window-close/early-exit/missing-assetsを含む。Node無し子PATHとowned listener停止を検査。Windows GUIログはscratch fresh-T5-windows-gui.log
- 旧screen contracts約24MiBとoracle二ファイルを削除。親requirements/design/architecture/tasksのAC4/AC7/AC10/T7/T13/T14等とAGENTS/README/公開12文書を新規ユーザー向けへ同期。旧work decisionsに撤回と最新根拠を追記。旧screen workは中止を維持し、新native workを後続へ
- 独立taskcheck T5 round1 CHECK ok/FINDINGS0。実端末/新規保存の本実装/認可/MCP/配布/IME/OS印刷の完成は主張せず、全体rewriteの未完了は親計画に保持する

## T6: 全体凍結後の検証（2026-11-15）
- code head c4290ed。Linux/Windows workspace build、両example事前build、fmt/clippy -D warnings、all-targets test成功。Cargo Linux125/Windows124、fail/ignored0。Unix限定symlink/special file検査が差1で、Windowsをskip/passへ変更していない
- Cargo JSON artifact一覧から各OS26本のcompiled test実体を選び、Linux PATH=/no-node-runtime、Windows PATH=C:\no-node-runtimeで全実行。各125/124件再pass、26本に0test binaryも含む。新しいunique試験が249件増えたとは数えない
- GUIとhelperはT5の最終同一codeで両OSlauncher各5/SCS各4case85step、Windows helper2種全pass。ここから製品sourceの変更無し。test工程でaidev smokeの生出力も記録する
- task跨ぎcross独立点検round1 CHECK ok/FINDINGS0。T6は検証/引継ぎ記録だけで製品差分を作らないため独立taskcheckの分母へ加えない（coding手順5）。新native screenへの引継ぎはnative-screen-handoff.md
- final-verification.jsonに範囲を記録。既存原典/実機証拠はcharset-evidence/wire-cleanup/scs-readingへ分離。Mac/OSIME/実印刷/clipboard/新製品Session/transport/設定/配布は未完了を保持し、cleanupの完成と全体rewriteを混同しない
