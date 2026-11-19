# 検証 — TN5250通信診断と再生

## T1

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットを実行し、各OSで33バイナリ・436件、失敗とignoredは0件でした。容量0・上限超過の拒否、最古イベントの欠落、sequence飽和、接続と読取側の分離、開設成功と期限超過を確認しました。

## T2

TN5250の `client,printer` と全ターゲットはLinux・Windowsネイティブで各33バイナリ・437件が成功しました。合成の制限付きstreamで部分writeの期限・取消、期限切れの未送信、二重終端の防止を確認しました。TCPでは受信待機の取消と未pollのwriteで診断が増えず、受信、flush、EOFが順に現れました。TLSの正常終了と信頼・名前の拒否でも固定情報だけを取得しました。

取消の書込結果だけを外した変異では `partial_write_timeout_and_future_drop_dispose_the_stream` が失敗し、復元後に成功しました。

## T3

TN5250の `client,printer` と全ターゲットはLinux・Windowsネイティブで各33バイナリ・443件が成功しました。Linuxの同構成のClippyも成功しました。分割入力、異なるwrite境界、期待との差・過剰送信、実行前の容量検査、EOFと明示shutdown、途中writeとflushの保留、flush失敗、I/Oが進まない間の合成期限を確認しました。

## T4

TN5250の `client,printer` と全ターゲットはLinux・Windowsネイティブで各33バイナリ・448件が成功しました。公開のTCP接続と合成再生で、画面のセル・欄・ナビゲーションとプリンターのSCSバイト・帳票ページ・完了状態を照合しました。接続単位で診断が独立し、プリンターではホスト側EOF、表示では呼出側shutdownを検証しました。認証providerが通信路をpollせず待機している場合、画面入力待ち、プリンターの出力判断待ちを独立の再生期限で終了しました。

表示の再生監視を外した変異では `replay_deadline_interrupts_an_auth_provider_without_transport_polling` が失敗しました。実装の復元後に成功を再確認しました。

## T5

LinuxとWindowsネイティブMSVCで `replay_session_probe` をoffline・lockedでビルドし、Node.js系ツールのないPATHで実行しました。固定応答は両OSで一致し、合成画面、SCS帳票とflush、診断の終端を確認しました。証跡は `verification/t5-replay.json` です。

## 正式テスト

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1069 | 1067 |
| workspaceのclient・printer featureと全ターゲット | 1419 | 1417 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 501 | 499 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ5972件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t5-replay.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。両OSでTCPの表示と帳票、TLSの信頼と拒否、終了と送信結果を確認 |
| AC2 | pass。明示有効化、接続単位の分離、固定情報と記録上限、欠落と番号飽和を確認 |
| AC3 | pass。分割、write境界、送信内容と順序、相手EOF・アプリshutdownを合成公開入口で確認 |
| AC4 | pass。step・byte上限、入力不足、過剰送信、flush失敗、保留中断、接続の外側からの期限を確認 |
| AC5 | pass。表の両OS、Node.js無し再実行、合成の公開入口と診断の記録範囲を確認 |

実機のデータは採取していません。通常接続への観測はローカルTCP/TLSで確認しました。Tauriやアプリの診断画面・ファイル保存、外部ホストでの診断、macOS実機はこの検証に含みません。

### 起動確認

```text
smoke: 20261119-native-tn5250-trace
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
Ran 21 tests in 1.769s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.054s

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
