# 検証 — TN5250の端末能力とTauriのWebView入力

## T1

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各667件、LinuxのClippyが通過した。ACSで採取したD9/70の標準8件と拡張8件を、両寸法、37・939、Unicodeの有効と無効についてGDSとTelnetを含む返信全体で照合した。D9/72の16件は両プロファイルで従来の返信と一致した。0x80を外して能力5を0x48にすると拡張のワイヤ照合が失敗した。公開TCPにおけるホストの能力選択はT2で検証する。

## T2

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各668件、LinuxのClippyが通過した。合成ホストが生のD9/70を読んで二つの寸法それぞれの標準・拡張画面を選び、標準画面のREAD、拡張選択欄のフラグ返信、窓の部分保存と復帰、古い画面版の拒否と切断後のEOFを確認した。画面印刷・WEC・強調、スクロールバー、D9/55ポインター、Unicodeの継続欄と語送りを検証する各公開TCPテストも、同じ能力申告を受けてから拡張命令を送るようにした。

## T3

Rustサーバーの全ターゲットはLinux 34件、Windowsネイティブ32件、TN5250 client・printerは両OSで各668件が通過した。失敗・ignoredは0件。Linuxで両パッケージのClippyが通過した。実HTTPと合成TCPでD9/70の拡張グループ、接続ハンドル、別Hostと別Origin、重複Origin、4096バイト上限、古い版の拒否、現行版での複数文字、非表示欄の秘匿と内部ホスト返信、GUI辺の投影、304応答、切断と再予約・終端を確認した。取消試験では、古い接続の待機中に新しい世代を予約し、古いハンドルで操作できないことを確認した。

## T4

Linuxでサーバー・デスクトップ・TN5250 client・printerの全ターゲット703件、WindowsネイティブでTN5250の全ターゲット668件。両OSで失敗・ignoredは0件、LinuxのClippyは通過。実際のTauriをNode.js無しPATHで起動する5シナリオが両OSで通過し、WebView内で端末フォームのJavaScriptが接続ボタンを操作可能にしたことを確認した。右・下の罫線を隣のセルの近辺として出し、重なった2種類の罫線の色と線種が残ることをTN5250の既存ケースに追加して確認した。実画面でのポインター・キーとワイヤの通し試験はT5で行う。

### 修正前の失敗

Linuxの初回起動確認で受付済みの `terminalAvailable` がstdoutへ転送されず、Windowsでも同じ判定が落ちた。Rust側の固定許可項目に追加し、両OSで合格した。

```text
$ python3 scripts/native-smoke.py
    assert all(rendered.get(key) is True for key in ('foundation', 'health', 'noticeVisible', 'terminalAvailable'))
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
$ powershell -NoProfile -File scripts/windows-smoke.ps1
{"scenario":"native-close","reason":"initial_render_mismatch","event":"smoke-failed"}
```

## T5

実TauriのWebKitGTKとWebView2で、標準24×80、拡張27×132をそれぞれ2回、合計8シナリオで確認した。子プロセスのPATHからNode.js、npm、npxを除いた。合成ホストはD9/70の生のプロファイルと寸法から画面を選択した。キー入力で合成欄の正確な5250返信が返り、非表示欄はWebViewに表示されなかった。拡張は罫線の色、選択ボタン、バー、窓と強調を描画で照合し、クリックで行9、桁18、AID 0x31を得た。アプリの切断後にホストがEOFを受けた。記録は `verification/t5-webview.json`。

Linuxは専用Xvfbと子PID確認の上でXTESTから入力した。Windowsは子の起動URLで照合した実WebView2のDevTools入力を使った。OSの日本語IME入力、PUB400の拡張専用DSM、macOS実機は未確認。既存のOS別起動試験に加えて、ウィンドウ入力の起動確認をこの専用スクリプトで実施した。

試験の調整では、選択直後の描画を待たずにキーを送り、Windowsの環境変数名の大小文字も取り違えた。UIの準備を測定してから入力し、WindowsのPythonが返すSYSTEMROOTを使用するようにした。ホストへ返る合成非表示欄とDDSの赤の期待値も、実際の試験データに合わせて修正した。

## T6

LinuxのRustサーバーとTN5250で全ターゲット702件、失敗・ignoredは0件。両OSの実TauriでT5の8シナリオを再実行した。非表示欄のカーソル位置とマスクはHTTP試験で照合した。Windowsの実WebView2で合成の変換途中入力を4回検証し、CSSの秘匿と取消、拡張画面の非表示カーソル位置への入力アンカーを確認した。コピーしたWeb資産の変換途中マスク条件を外すと、WebView2のマスク検査が失敗した。結果は `verification/t6-webview.json`。日本語IMEの実入力は親T5の残項目。

## 正式試験 R1

Linuxは直列、Windowsネイティブは通常構成で全体を実行しました。

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1291 | 1289 |
| workspaceのclient・printer featureと全ターゲット | 1641 | 1639 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 723 | 721 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ7304件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t6-webview.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACSの標準・拡張各8組、CCSID・Unicodeと画面寸法、D9/72とHTML DDS、MSVCとLinuxのワイヤを確認 |
| AC2 | pass。合成ホストが申告によって窓、部分退避、選択、バー、プログラマブルマウス、画面印刷、強調、語送りの経路を選ぶことを確認 |
| AC3 | pass。実HTTPのHost・Originと接続ハンドル、世代取消、変更前の版からの入力拒否、同一画面の再取得、実WebViewの接続と切断 |
| AC4 | pass。両実WebViewの画面描画と非表示欄、窓、バー、ボタン、罫線、強調の描画、キーとポインターのホスト応答を確認 |
| AC5 | pass。LinuxのX11/WebKitGTKとWindowsネイティブのWebView2でNode.js無しの標準・拡張を各2回 |

現在のPUB400専用DSM、macOS実機、日本語IMEのOS入力は未確認です。Windowsの試験は実WebView2のDevTools入力イベントで実行し、合成の変換途中入力の秘匿と取消も確認しました。

### 失敗の証跡

正式試験のこのラウンドでは失敗が発生していません。

### 起動確認

```text
smoke: 20261119-native-tn5250-webview-capabilities
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true, "settings_opened": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true, "settings_opened": false}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true, "settings_opened": false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/pcml_native
{"prepared":true,"arguments":2,"frame_bytes":71,"network":false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 6, "cancel_cases": 2, "passed": 12, "nodefree_child": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/display_session_probe --self-check
{"version":1,"ok":true,"network":false}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn5250_session_live.py
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/printer_session_probe --self-check
{"version":1,"ok":true,"loopback":true,"report":true,"reply_flushed":true,"closed":true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
{"version":1,"ok":true,"display":true,"printer":true,"trace":true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 12 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.602s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.052s

OK
....
----------------------------------------------------------------------
Ran 4 tests in 0.004s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

## T7 — 正式レビューR1からの修正

LinuxとWindowsネイティブの実WebViewで、従来の標準24×80と拡張27×132を各2回、拡張24×80のバー試験を各2回実行しました。Node.js無しPATHでホストが行末をまたぐ横バーを表示し、クリック不可域で完了したドラッグからD9と量100を受け取りました。復帰直後は縦バーが空白で、属性の右隣のつまみ位置で同位置ドラッグを完了すると再描画されました。直後の変更読み取りはカーソルとAID 0だけを返しました。ポインターを画面外に出し、内部に戻して解放してもAIDは届かず、その後の通常クリックは届きました。

Linuxの対象全40ターゲットで702件が合格し、失敗とignoredは0件でした。同値のC1による上書き、保存後の物理塗装、80桁と132桁の横位置を対象試験に追加して4件を再実行しました。Clippyとfmtも通過しました。

WebView2では押下後の画面外のポインター移動が周囲のページ要素に届くことを観測し、ページでイベントを受けて取消するようにしました。この取消を一時コピーから外すと、Linuxの試験はホストへの意図しないAIDを検出して失敗しました。証跡は `verification/t7-webview.json` です。

## 正式試験 R2

Linuxは直列、Windowsネイティブは通常構成で全体を実行しました。

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1291 | 1289 |
| workspaceのclient・printer featureと全ターゲット | 1641 | 1639 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 723 | 721 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ7304件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンド、Windowsのネイティブ起動・終了5ケースが通過しました。公開入口は両OSで `verification/t7-webview.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACSの標準・拡張各8組、CCSID・Unicodeと画面寸法、D9/72とHTML DDS、MSVCとLinuxのワイヤを確認 |
| AC2 | pass。合成ホストが申告によって窓、部分退避、選択、バー、プログラマブルマウス、画面印刷、強調、語送りの経路を選ぶことを確認 |
| AC3 | pass。実HTTPのHost・Originと接続ハンドル、世代取消、変更前の版からの入力拒否、同一画面の再取得、実WebViewの接続・離脱取消・切断 |
| AC4 | pass。両実WebViewの画面描画と非表示欄、窓、バー、ボタン、罫線、強調の描画、キーとポインター、バーの行またぎと部分復帰、ホスト応答を確認 |
| AC5 | pass。LinuxのX11/WebKitGTKとWindowsネイティブのWebView2でNode.js無しの標準・拡張を各2回、拡張24×80でバーを各2回 |

現在のPUB400専用DSM、macOS実機、日本語IMEのOS入力は未確認です。Windowsの試験は実WebView2のDevTools入力イベントで実行し、合成の変換途中入力の秘匿と取消も確認しました。

### 失敗の証跡

正式試験のこのラウンドでは失敗が発生していません。

### 起動確認

```text
smoke: 20261119-native-tn5250-webview-capabilities
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true, "settings_opened": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true, "settings_opened": false}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true, "settings_opened": false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/pcml_native
{"prepared":true,"arguments":2,"frame_bytes":71,"network":false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 6, "cancel_cases": 2, "passed": 12, "nodefree_child": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/display_session_probe --self-check
{"version":1,"ok":true,"network":false}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn5250_session_live.py
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/printer_session_probe --self-check
{"version":1,"ok":true,"loopback":true,"report":true,"reply_flushed":true,"closed":true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
{"version":1,"ok":true,"display":true,"printer":true,"trace":true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 12 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.587s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.048s

OK
....
----------------------------------------------------------------------
Ran 4 tests in 0.002s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

## T8 — バーと同じセルのDDS罫線

合成ホストが同じセルに赤いDDS罫線と縦バーを描き、隣の罫線、重なる罫線、バー、ボタン、窓、カーソルを画素またはウィンドウ表示で確認しました。修正前のLinuxでは重なる罫線だけを検出できませんでした。描画順の修正後、Linuxの実WebKitGTKとWindowsネイティブの実WebView2がそれぞれ6ケースに成功しました。標準24×80と拡張27×132を各2回、拡張24×80のバー経路を各2回検証しました。証跡は `verification/t8-webview.json` です。

## 正式試験 R3

Linuxは直列、Windowsネイティブは通常構成で全体を実行しました。

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1291 | 1289 |
| workspaceのclient・printer featureと全ターゲット | 1641 | 1639 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 723 | 721 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ7304件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンド、Windowsのネイティブ起動・終了5ケースが通過しました。公開入口は両OSで `verification/t8-webview.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACSの標準・拡張各8組、CCSID・Unicodeと画面寸法、D9/72とHTML DDS、MSVCとLinuxのワイヤを確認 |
| AC2 | pass。合成ホストが申告によって窓、部分退避、選択、バー、プログラマブルマウス、画面印刷、強調、語送りの経路を選ぶことを確認 |
| AC3 | pass。実HTTPのHost・Originと接続ハンドル、世代取消、変更前の版からの入力拒否、同一画面の再取得、実WebViewの接続・離脱取消・切断 |
| AC4 | pass。両実WebViewの画面描画と非表示欄、窓、バー、ボタン、罫線、強調の描画、キーとポインター、バーの行またぎと部分復帰、バー上に重なるDDS罫線、ホスト応答を確認 |
| AC5 | pass。LinuxのX11/WebKitGTKとWindowsネイティブのWebView2でNode.js無しの標準・拡張を各2回、拡張24×80でバーを各2回 |

現在のPUB400専用DSM、macOS実機、日本語IMEのOS入力は未確認です。Windowsの試験は実WebView2のDevTools入力イベントで実行し、合成の変換途中入力の秘匿と取消も確認しました。

### 失敗の証跡

Windowsの初回は起動試験とビルドが重なり、使用中の実行ファイルをビルドが置き換えられずOSエラー5で止まりました。起動試験プロセスの終了を確認してからビルド・全体回帰・起動確認の順に実行し、いずれも成功しました。正式集計の失敗0は再実行完了時の試験結果です。

### 起動確認

```text
smoke: 20261119-native-tn5250-webview-capabilities
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true, "settings_opened": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true, "settings_opened": false}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true, "settings_opened": false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/pcml_native
{"prepared":true,"arguments":2,"frame_bytes":71,"network":false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 6, "cancel_cases": 2, "passed": 12, "nodefree_child": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/display_session_probe --self-check
{"version":1,"ok":true,"network":false}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn5250_session_live.py
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/printer_session_probe --self-check
{"version":1,"ok":true,"loopback":true,"report":true,"reply_flushed":true,"closed":true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
{"version":1,"ok":true,"display":true,"printer":true,"trace":true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 12 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.953s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.119s

OK
....
----------------------------------------------------------------------
Ran 4 tests in 0.002s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```
