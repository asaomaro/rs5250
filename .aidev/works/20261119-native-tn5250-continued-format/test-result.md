# 検証結果 — TN5250継続欄の定義とホスト入出力

## T1

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各572件、失敗とignored 0。LinuxのClippyを通過した。両画面寸法で複数レコードの初期FFW継承、途中の標準欄、SBA再利用、不正区間・寸法・重複、未完と完了後のCFT/SOH/CUを確認した。追加3試験は実装前にUnsupportedFeature(FieldControl)で失敗し、実装後に通過した。既存の構造エラー用fixtureの0x8600を、同じロールバックを検証できる未対応0x8680へ変更した。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各573件、失敗とignored 0。LinuxのClippyも通過した。176本の合成ワイヤを照合し、普通、GUI混成、開いた鎖、先頭だけのSBA、区間の最大返送長、DBCSの全件・変更、WCCと保持を確認した。実装前は継続READのUnsupportedFeatureで失敗した。最初の実装では最後のSI/SOを結合した全件READの空白が2バイト不足し、F6を読み直して修正後にすべて通過した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各574件、失敗とignored 0。LinuxのClippyも通過した。64本の合成ワイヤで、区間単位のSBCS、DBCSのSO/SIとNUL補完、空、最大幅、指定SBAと後続、0x10050141後の内容を確認した。未消費本文の拒否を外す変異で回帰試験が失敗し、復元後に通過した。

## T4

LinuxとWindowsネイティブのTN5250 client・printer全ターゲットで各577件が通過し、失敗とignoredは0。LinuxのClippyも通過した。新規3件で空の未完と先頭がある未完の復帰、不正な鎖の原子的拒否、部分復帰とSysReq中の表の所有を検証した。実装前は2件が失敗し、修正後は3件とも通過した。

## T5

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各578件、失敗とignored 0。LinuxのClippyも通過した。公開TCPでCCSID 37・939を各1回実行し、3区間の投影とF7で観測した書き込み後のREAD、CU、復帰後の再READを確認した。両OSでNode.jsのないPATHから、継続欄を含む保存・復帰の再生を確認した。

## 正式テスト

初回のLinux既定featureの全体試験で、HTTPサーバーの終了後にTCPが接続でき、`lifecycle_can_be_used_from_an_existing_tokio_runtime` が1件失敗しました。拡張窓の正式試験でも同じ行で失敗した記録があります。今回の既存バイナリによる単独15回は通過しました。Linuxの全体試験は `RUST_TEST_THREADS=1` で再実行し、以下に再実行結果を載せます。失敗の原因は未確認です。

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1199 | 1197 |
| workspaceのclient・printer featureと全ターゲット | 1549 | 1547 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 631 | 629 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ6752件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t5-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACSをCCSID 37・939と両寸法・別SBAで反復し、継続欄の定義と受付状態を照合 |
| AC2 | pass。標準・拡張欄の順序、先頭のSBA、連結、DBCSとMDT、WCC消去 |
| AC3 | pass。D9/54の各区間からの書き込み、容量、SO/SI、後続オーダー、否定応答と原子性 |
| AC4 | pass。CFT・SOH・CU、全件と部分の復帰、SysReq、未完状態、不正な鎖と予算 |
| AC5 | pass。CCSID 37・939の公開TCPとNode.js無し再生を両OSで確認 |

専用DSMの現在のPUB400での発行は未確認です。通常のPUB400端末接続は前workで2回通過しています。継続欄の端末操作と語送りは親T10-15-2・3、能力申告はT10-18で追跡します。macOS実機は未確認です。

### 起動確認

```text
smoke: 20261119-native-tn5250-continued-format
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
Ran 21 tests in 1.763s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.052s

OK
....
----------------------------------------------------------------------
Ran 4 tests in 0.003s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

## T6

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各579件、失敗とignored 0。LinuxのClippyも通過した。新規回帰試験は修正前にCCSID 37のWCCで失敗し、修正後は37・939、80・132列、WCC・D9/54の8ケースを通過した。ACSの幅広文字と透過データの64点の観測をF17へ記録した。

## 正式再試験 R2

F17の修正後、Linuxは全体を直列、Windowsネイティブは通常構成で実行しました。

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1200 | 1198 |
| workspaceのclient・printer featureと全ターゲット | 1550 | 1548 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 632 | 630 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ6758件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t5-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACSをCCSID 37・939と両寸法・別SBAで反復し、継続欄の定義と受付状態を照合 |
| AC2 | pass。標準・拡張欄の順序、先頭のSBA、連結、DBCSとMDT、WCC消去 |
| AC3 | pass。D9/54の各区間からの書き込み、容量、SO/SI、後続オーダー、否定応答と原子性 |
| AC4 | pass。CFT・SOH・CU、全件と部分の復帰、SysReq、未完状態、不正な鎖と予算 |
| AC5 | pass。CCSID 37・939の公開TCPとNode.js無し再生を両OSで確認 |

専用DSMの現在のPUB400での発行は未確認です。通常のPUB400端末接続は前workで2回通過しています。継続欄の端末操作と語送りは親T10-15-2・3、能力申告はT10-18で追跡します。macOS実機は未確認です。

### 起動確認

```text
smoke: 20261119-native-tn5250-continued-format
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
Ran 21 tests in 1.668s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.078s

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
