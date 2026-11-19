# 検証 — TN5250罫線付き画面の保存と復帰

## T1

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットは各35バイナリ・467件が成功しました。別々の二面、明示空、保持予算と候補の原子性、単独ローカル入力と次のホスト受信、保留テープ再開後の表示を確認しました。

ホストレコード完了時の再合成を外した変異で `an_independent_local_input_preserves_visible_grid_until_the_next_host_record` が失敗し、復元後に成功しました。

## T2

Linux・WindowsネイティブのTN5250 `client,printer` と全ターゲットは各35バイナリ・470件が成功しました。表示先が重なる上下・左右の辺、矩形消去直後とホスト完了の後、画面外に回り込まない最後の行と桁、0x60で置き場と可視面を消す条件を確認しました。

矩形で可視面を消す処理を外した変異では `visible_rectangle_removes_coincident_targets_before_the_source_is_recomposed` が失敗し、復元後に成功しました。

## T3

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットは各35バイナリ・478件が成功しました。LinuxのClippyも通過しました。置き場と可視面の往復、明示空、27行から24行への復帰、行をまたぐ部分領域の外側、末尾の長さ・重複・容量超過、不正復帰時のレコード全体の原子性を確認しました。

部分領域の外側を保持せずに可視面を組み立てる変異で `partial_restore_updates_flat_visible_region_even_when_crossing_a_row` が失敗し、復元後に成功しました。

## T4

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットは各35バイナリ・481件が成功しました。LinuxのClippyも通過しました。同一レコード中の先行罫線、初回の空行退避、ネット復帰後に行だけを戻すこと、続くWTDまたは同寸クリアの再合成、行の罫線を加えた保持上限超過の原子性を確認しました。

退避していた可視辺を復元しない変異で `wec_ack_after_network_restore_replaces_the_saved_row_only` が失敗し、元の実装では成功しました。

## T5

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットは各35バイナリ・487件が成功しました。LinuxのClippyも通過しました。局所のResetとEnter、ホストWTDの再開、内部ネット復帰とホスト側置き場の維持、27×132から24×80への可視プレフィックス、旧右端の固定、部分復帰で外側の通常辺も残ることを確認しました。

罫線付き27×132の保留テープでは、従来の32 MiB累積Workingで72文字を入力した後、73文字目が上限で拒否されました。既定を64 MiBにして130文字すべてとEnter応答の実データを照合しました。これは累積割当量の上限であり、保持上限は2 MiBです。

旧右端を固定しない変異で `sysreq_resize_recovers_flat_visible_positions_and_current_host_source` が失敗し、元の実装では成功しました。

## T6

LinuxとWindowsネイティブで公開 `display_grid` の5件が成功しました。ACSと同じ合成フレームの件数・ハッシュを、全画面・部分保存、WECの同一レコード、SysReqのReset・Enterで照合しました。両OSでNode.jsの無いPATHからスタンドアロンの `replay_session_probe --self-check` を起動し、保存応答、消去と復帰後の文字・罫線・色と線種を確認しました。

公開セッション再生から復帰命令だけを外した変異は失敗し、復元後は元のJSONで成功しました。

## 正式テスト

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1110 | 1108 |
| workspaceのclient・printer featureと全ターゲット | 1460 | 1458 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 542 | 540 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ6218件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t6-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACSを直読し、合成JVMの両経路、WECとSysReq、同寸・異寸の復帰を照合 |
| AC2 | pass。全画面・部分・空・異寸の往復、物理位置、色・線種と独立する辺、文字と欄を照合 |
| AC3 | pass。WECとSysReqの局所解除、独立したネット復帰、保留WTDの続きと完了時の再合成を照合 |
| AC4 | pass。保存末尾、宣言長・範囲・重複、固定辺、保持と作業の境界、不正復帰の原子性 |
| AC5 | pass。両OSの通常およびclient・printer、Node.js無し再実行、実際の保存応答を使う公開セッション |

罫線付き保存の専用DSMを用いた実機試験は未確認です。ACSとRustの比較は合成対向です。拡張機能の申告、窓・選択欄・スクロールバーとTauri描画は後続です。macOS実機は未確認です。

### 起動確認

```text
smoke: 20261119-native-tn5250-grid-snapshot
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
Ran 21 tests in 1.990s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.072s

OK
....
----------------------------------------------------------------------
Ran 4 tests in 0.005s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```
