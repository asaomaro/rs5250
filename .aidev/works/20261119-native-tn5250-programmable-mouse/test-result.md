# 検証 — TN5250のプログラマブルマウス

## T1

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各624件が成功し、失敗とignoredは0件。LinuxのClippyも通過した。導入前は合成WTDのD9/55がUnsupportedFeature。追加3件で有効長と次の命令、予約値、定義の累積・置換・解除、第一位置の上限、異常な定義と端数の前の値の維持、Clear Unit・Clear Format・D9/5Fの差を確認した。

## T2

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各628件、LinuxのClippyが通過した。追加4件で、ボタン・Shift、0x00の単発・二段階AID、加工・生・全欄・座標のみのREAD、待機READの第一位置、マーカーとホスト罫線、右端の両形状を確認した。実装前は公開二段階と単発に効果が出ず、R1の修正前は非最終行の右端で右辺の回帰が失敗した。F10のACSは両入口で次の行頭を更新した。Rustは元の行の右辺に枠を閉じ、返信の位置を保持する。

## T3

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各633件、LinuxのClippyが通過した。追加5件で、GUIの優先順、FCW 0x8A、Shift、メッセージ行のエラー解除、必須埋めと窓をまたぐ絶対クリック、プルダウン解除、自動AID送信後のカーソル復帰を確認した。実装前はバーと選択欄よりD9/55が先に動き、FCW 0x8AはUnsupportedFeature、エラー行以外も入力が受理された。F11のACS追加12件で窓の絶対クリックと選択欄のAIDを照合した。

## T4

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各637件、LinuxのClippyが通過した。追加4件でロック中の先着一件、ゼロAIDと二段階保留の拒否、別READへの予約、先行Enterとの順序および操作IDを確認した。実装前はロック中の単発予約の回帰が失敗した。F12は両入口の4経路で、解除時にREADがない場合の先行AIDの扱いを確認した。

## T5

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各642件、LinuxのClippyが通過した。追加5件で既定500msとネイティブ指定、期限と操作IDの照合、発火一回、二段階と座標、D9/55の定義解除、別AIDとClear Unit・SysReq、受理後の施錠とREADを確認した。再生セッションで仮想時刻を249msと251msへ進め、通常の100ms通信作業期限から独立した版公開と正確なワイヤ一回を確認した。F13のACS追加32件を記録した。

## T6

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各647件、LinuxのClippyが通過した。追加5件で定義と二件のFCW 0x8Aを全・部分復帰し、マーカーの範囲、確定済み二段階AIDと一回のREAD、重複など十種の不正保存によるロールバック、古いタイマー・施錠中の操作の破棄、ローカルSysReqでの組の保持を確認した。F14のACS追加24件を記録した。

## T7

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各648件、LinuxのClippyが通過した。新しい公開TCP試験で版の拒否、無効な座標の拒否、同じ表示内のマーカー、全画面の保存・復帰、新規の二段階操作による第一位置を含む返信、および期限待ちでの切断を確認した。両OSでNode.jsなしのPATHから公開再生probeを起動し、復帰した定義によるAIDのワイヤを照合した。PUB400専用DSMとmacOS実機は未確認。D9/70申告とTauriでの実画面入力はT10-18へ引き継ぐ。

## 正式試験 R1

Linuxは直列、Windowsネイティブは通常構成で全体を実行しました。

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1269 | 1267 |
| workspaceのclient・printer featureと全ターゲット | 1619 | 1617 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 701 | 699 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ7172件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t7-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACS原典と両入口・CCSIDにまたがる326件の測定、定義の追加・置換・解除、異常応答を照合 |
| AC2 | pass。ボタン・Shift、単発と二段階、罫線マーカー、選択欄とバーの優先、必須埋め |
| AC3 | pass。座標、加工・生・全欄READ、公開TCPの両座標、二つのAID待機と送出順序 |
| AC4 | pass。全・部分復帰、FCW、完了済み第一座標、SysReq、無効座標、旧版と資源、待ち時間の取消 |
| AC5 | pass。LinuxとWindowsネイティブの公開TCPおよびNode.jsを除いた公開再生 |

現在のPUB400専用DSMとmacOS実機は未確認です。D9/70の能力申告と実WebViewの入力経路は親T10-18で追跡します。

### 失敗の証跡

正式試験のこのラウンドでは失敗が発生していません。

### 起動確認

```text
smoke: 20261119-native-tn5250-programmable-mouse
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
Ran 21 tests in 3.046s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.194s

OK
....
----------------------------------------------------------------------
Ran 4 tests in 0.008s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

## T8

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各649件、LinuxのClippyが通過した。公開TCPでロック中の予約と、期限後にREADを待つAIDの両方を試した。BINARYを解除して再交渉した後に新しいREADを開き、Enterだけが一度送られることを確認した。修正を一時的に外すと、テストは期限後のAIDを検知して失敗した。

```text
test record_mode_exit_discards_pointer_without_a_delivery_receipt ... FAILED
old AID elapsed, timed=true
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 18 filtered out; finished in 0.04s
```

## 正式試験 R2

Linuxは直列、Windowsネイティブは通常構成で全体を実行しました。

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1270 | 1268 |
| workspaceのclient・printer featureと全ターゲット | 1620 | 1618 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 702 | 700 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ7178件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t7-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACS原典と両入口・CCSIDにまたがる326件の測定、定義の追加・置換・解除、異常応答を照合 |
| AC2 | pass。ボタン・Shift、単発と二段階、罫線マーカー、選択欄とバーの優先、必須埋め |
| AC3 | pass。座標、加工・生・全欄READ、公開TCPの両座標、二つのAID待機と送出順序 |
| AC4 | pass。全・部分復帰、FCW、完了済み第一座標、SysReq、無効座標、旧版と資源、待ち時間の取消 |
| AC5 | pass。LinuxとWindowsネイティブの公開TCPおよびNode.jsを除いた公開再生 |

現在のPUB400専用DSMとmacOS実機は未確認です。D9/70の能力申告と実WebViewの入力経路は親T10-18で追跡します。

### 失敗の証跡

正式試験のこのラウンドでは失敗が発生していません。

### 起動確認

```text
smoke: 20261119-native-tn5250-programmable-mouse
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
Ran 21 tests in 1.562s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.054s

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
