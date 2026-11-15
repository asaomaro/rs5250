# テスト結果: native表示datastream・有界な状態適用

## 実行したもの
T8で実行した最終ソース固定後の検証を引き継ぎ、このtest工程で19+4ファイルhash、実装のcommit差分無し、全ログのexit/件数/ignored=0と各受け入れ基準を再照合した。工程開始時刻を遡及せず、同じソースの正常試験を再実行して件数を増やさない。

- Linux `python3 /tmp/ts5250-display-final-linux-check.py`: fmt、workspace build、SCS/TN examples、clippy -D warningsすべてexit0。workspace39 binaries / **265 passed・0 failed・0 ignored**
- Windows `python3 /tmp/ts5250-wire-final-windows-check.py display-final`: 同6checksすべてexit0。native MSVC39 binaries / **264 passed・0 failed・0 ignored**。差1件は既存Unix固有試験
- Linux `python3 /tmp/ts5250-wire-final-compiled.py`: compiled全39本を `PATH=/no-node-runtime` から実行し成功。Windowsもcompiled全39本をNodeなしPATHから成功。同じ試験の反復であり上の529へ重複加算しない
- 両OS native起動5casesずつ（10）、SCS4cases/85stepsずつ（8）、Windows helper2suites（2）成功。実際のnative focus/trusted inputを確認。自動GUIを実IME/OS印刷の合格へ読み替えない
- 実機は2独立接続、各同一incoming GDSをLinux/WindowsへRAM適用（4platform比較）。actual host表示のgeometry/FFT件数/全欄masked公開文字一致、payloadとlive digestは非永続。`live-display-comparison.json`
- testメトリクスは529 Rust tests＋10 native起動cases＋8 SCS cases＋2 helper suites＋4 live比較＝**553 passed / 0 unresolved failed**。85stepやcompiled再実行・guard変異を別passへ加算しない
- T1–T8の段階的検証/変異/独立点検は各 `t*-validation.md`、numeric観測と `measurement-evidence.json`。最終probe8試験は529に含まれる

## 受け入れ基準ごとの判定
- AC1: pass — design対応表/typed Unsupported/各原典factを追跡。新しいDisplayState/Effects/native v1だけを公開し、旧Node型/API/JSON保存/初回移行readerを持たない
- AC2: pass — One/Two/Fourと全consumer、retained欄shape/FFW reuse、NLS/Unicode unit/canonical幅、projectionをnative直接試験＋ACS切出しで比較。D13/D24/D30/D32は実測した情報保持差として明示し、全plane一致としない
- AC3: pass — clear/roll/WCC/read/query意図、WEC suspend/ack、native full/partial保存/復元と全欄format操作を検証。完全READ送信/capability bytes/host echoは後続のまま
- AC4: pass — operand全cut、typed拒否、通常/継続の失敗原子性、予算exact/-1、inactive実保持、Working単調、shared tape、Four秘匿/Debug/公開walkerとprobe全欄maskを検証。変異は各時点のsourceで行い、以前の全変異を最終ソースですべて再実行したとは主張しない
- AC5: pass — F62の2独立接続/4platform比較、actual24×80/FFT2/非blank579、startup73byte除外/display891byte適用、source One/no-unmasked-control確認。匿名受信だけに限定し、秘密/画面/識別子/live hashを追跡しない
- AC6: pass — 両OS build/examples/fmt/clippy/test/compiled Nodeなし、必要native回帰が成功。公開文書/親T10-3計画へ具体境界を引継ぎ、全移行完了とはしない

## 失敗の証跡
この正式test工程で新たな製品失敗は発生していない。T8の観測・GUI環境失敗は以下を成功へ含めず保持し、修正後/環境調整後の成功runと区別する。

```
$ node --env-file=.env.pub400-verification.local /tmp/ts5250-native-display-datastream-reference/live-display-compare-loader.mjs > /tmp/ts5250-display-live-comparison.json
{"ok": false, "stage": "anonymous_display_proxy", "category": "java_result:['COMPARE_EXCEPTION NullPointerException']:1:1"}
$ python3 /tmp/ts5250-display-final-windows-gui.py
{"stage":"main-focus","reason":"native_click_obstructed","event":"scs-native-failed"}
$ python3 /tmp/ts5250-display-final-windows-scs-retry.py
{"stage":"main-focus","reason":"native_input_intervened","event":"scs-native-failed"}
```

ACSの観測設定はD21のFullUnicode=trueを明示・実値確認して2run再取得（F62/D39）。Windowsはユーザーが入力を止めた後、元の所有/focus/input介入ガードを変えず再実行し、4cases/85stepsが成功した。T8の先行失敗は `t8-validation.md` にも保持する。

## 起動確認（smoke）
専用Xvfb/X11にてT8で実行済みの生出力:

```
smoke: 20261115-native-display-datastream
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
libEGL warning: DRI3 error: Could not get DRI3 device
libEGL warning: Ensure your X server supports DRI3 to get accelerated rendering
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 2 本)
```

Windowsの帳票成功runの生出力:

```
{"engine":"native-webview2","kind":"main","steps":28,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}
{"engine":"native-webview2","kind":"raw-paint","steps":22,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}
{"engine":"native-webview2","kind":"width-mismatch","steps":13,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}
{"engine":"native-webview2","kind":"reading-width","steps":22,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}

```

今回の新入口display_probeは検証exampleで、通常の製品起動オプション/CLIではないためsmokeCommandsへ追加しない。専用compiled黒箱4試験とunit4試験、両OS examples build、実機RAM経由で実行済み。製品の最初の使える状態は既存Rust HTTP/native Tauriの基盤画面で検証する。表示処理と新端末UIの結線は未完了として親へ残す。

## 未検証の穴（skip / 環境不足）
今回のACで要求した試験の未実行/skipは0。macOS実機はユーザーの指定により対象外で、Windows/Linux成功をmacOS対応済みとはしない。以下は本workの明示的対象外・親T10以降の未完了であり、今回の合格に混ぜない:

- 完全keyboard editing/READ-MDTと全入力完了検査、capability reply全生成、Session/socket/TLS/trace/PrinterSession
- native保存積荷の実host echo、GUI/ENPTUI/HTML DDSや未対応FCW全体、任意SBCS FontMetricsでの配置
- 新端末UI、OS IME/clipboard/実印刷/PDFと各frontend/認証・所有・信頼設定との結線
- 旧Node形式/APIの互換や初回移行は提供しない。必要なコンバータは別プログラムの責務

親T10全体、T5/T6/T7/T11–T14は未完了のまま。全task crossはCHECK ok/FINDINGS 0、正式reviewはこのtest承認後に実施する。
