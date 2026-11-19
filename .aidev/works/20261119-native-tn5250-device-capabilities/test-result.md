# 検証結果 — TN5250拡張書き込みと能力申告

## T1

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各564件、失敗とignored 0。LinuxのClippyは成功した。37と939で非バイパス・バイパス、MDT、予約、制御バイト、先頭位置、負の応答と後続停止を確認した。宣言6・最大返送12の欄、負の最大返送長、両寸法の最終セルから先頭へのSBA進行を確認した。修正前は3つの回帰試験がUnsupportedFeature(Order)で失敗し、修正後は通過した。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各567件、失敗とignored 0。LinuxのClippyも成功した。0xC0と対応する3つのCCSID、コード単位による容量、0x10050141/155、欄の内部、MDT、奇数本文の原子性を確認した。修正前はコード単位数と非対応CCSIDの回帰が失敗し、修正後は通過した。表示幅のガードを外す変異で明示Unicode欄の回帰が失敗し、ガードの復元後に通過した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各568件、失敗とignored 0。LinuxのClippyも成功した。ACSの16構成のD9/70のうちENPTUI無効の8構成を既存の値と照合し、ENPTUI有効の8構成が差分の4バイトを除いた完全なGDSで一致することを追加試験にした。既存D9/72の正・負を繰り返した。親T10-15〜18に申告のための機能を追記した。

## T4

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各569件、失敗とignored 0。LinuxのClippyを通過した。公開TCPでD9/70・72、通常欄へのEBCDIC・Unicode、否定応答後に同じ欄をREADできること、更新後の画面版とMDT READを検証した。両OSのNode.jsなしの再生で両書き込みのセルが保存・復帰した。PUB400の通常端末にはLinuxから認証なしで2回接続し、サインオン画面の表示と正常切断を確認した。現PUB400の専用DSMが出すD9/54・照会は未確認。結果はverification/t4-public-probe.jsonとverification/t4-standard-live.json。

## 正式テスト

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1190 | 1188 |
| workspaceのclient・printer featureと全ターゲット | 1540 | 1538 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 622 | 620 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ6698件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t4-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACSの反復GDSと独立WSFでD9/54・70・72の形、応答と物理面を照合 |
| AC2 | pass。通常欄のEBCDIC、Unicode、最大返送長、SO/SI、MDT、否定応答、表示幅と原子性 |
| AC3 | pass。現行D9/70をCCSID・寸法・Unicodeと照合し、能動申告に必要な機能を親T10-15〜18へ記録 |
| AC4 | pass。関連WDSFの状態を記録し、負の応答と切断、予算と既存の処理を確認 |
| AC5 | pass。公開TCP、Node.js無しの再生、両OSの対象テスト。PUB400の標準画面と専用DSMの観測範囲を記録 |

専用DSMの現PUB400での発行は未確認です。通常のPUB400端末接続を行い、独自WDSFはACSとの合成対向で確認しました。継続欄・語送り・マウス・画面印刷と申告は親T10-15〜18で追跡します。macOS実機は未確認です。

### 起動確認

```text
smoke: 20261119-native-tn5250-device-capabilities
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
Ran 21 tests in 1.826s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.067s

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
