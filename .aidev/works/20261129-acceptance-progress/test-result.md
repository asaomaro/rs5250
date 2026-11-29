# テスト結果: 利用経路別の受入進捗

## 実行したもの

- `python3 -I scripts/tests/test_migration_progress.py` — 12 passed / 0 failed / 0 skipped
- `python3 scripts/migration-progress.py --check` — 66.7％ / full 50.0％、生成物一致
- CLIへの入力形状18通り — null・配列・数値・文字列・空object・不正要素とevidenceの形をすべてexit1、stdout空、構造化エラーで拒否
- origin保存guardだけを無効化するメモリ上の変異 — origin間で総和1を維持しつつ重みを移す回帰試験が期待どおり失敗。ファイルは変更していない
- タスク別独立点検と横断点検 — 指摘の修正後すべてCHECK ok

## 受け入れ基準ごとの判定

- AC1: pass — 既存14分類を各1、133経路へ独自に棚卸し。受入71経路・残62経路の件数は診断情報で得点には使わない。HPTの結合証拠不足とOS粒度の偏りは独立点検で修正
- AC2: pass — 受入重み1121/120を14で割り66.7％、完全受入7/14で50.0％。同版前回差0、新完了なし。旧概算60％・親チェック8/14と比較不能。別版の差分はnull
- AC3: pass — 証拠3役割、存在パス、重複ID/key、指紋、分数・origin保存、同版定義変更、生成ずれの拒否を試験。負例は現行台帳ではなく初版fixtureから独立生成
- AC4: 更新規約・README・AGENTS・親台帳の案内とsmokeのCLIを同期。正式独立reviewは指摘0。deliverでタスク別履歴を保持してmain反映する

## 失敗の証跡

製品・CLIの通常回帰試験では失敗なし。環境準備でXvfbの動的display割当てがWSLgのsocketディレクトリに書き込めず失敗した。固定の隔離displayと`-pn`で読み書き可能なabstract socketを使う構成へ変更した。製品コード・ユーザー画面は変更していない。

意図的変異の実出力（失敗が期待結果）:

```
F
======================================================================
FAIL: test_split_cannot_redistribute_weight_between_origins (progress_tests.AcceptanceProgress.test_split_cannot_redistribute_weight_between_origins)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/workspaces/ts5250-rust/scripts/tests/test_migration_progress.py", line 125, in test_split_cannot_redistribute_weight_between_origins
    with self.assertRaisesRegex(ValueError, 'original weights lost'):
AssertionError: ValueError not raised

----------------------------------------------------------------------
Ran 1 test in 0.011s

FAILED (failures=1)
mutation: conservation guard disabled -> regression failed as expected
```

## 起動確認（smoke）

検証環境: 既存Linux debug成果物、NodeなしPATH、専用Xvfb :187・1600x1000、GUIは直列。XvfbはUbuntu配布debをリポジトリ外へ展開し、終了時に停止。aidev smokeは19コマンドすべてpass。生出力:

```
smoke: 20261129-acceptance-progress
$ python3 scripts/migration-progress.py --check
OK 66.7% / full 50.0%
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true, "settings_opened": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true, "settings_opened": false}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true, "settings_opened": false}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/native-authority-smoke.py
{"accounts": true, "cookie_revocation": true, "bearer_restart_and_revocation": true, "settings_restart_and_conflict": true, "node_tools_removed_from_path": true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/native-multiprotocol-live.py --self-check
{"anonymous_prompt_classifier": true, "network_used": false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/pcml_native
{"prepared":true,"arguments":2,"frame_bytes":71,"network":false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
..................................
----------------------------------------------------------------------
Ran 34 tests in 1.522s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
...........
----------------------------------------------------------------------
Ran 11 tests in 0.040s

OK
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 9, "cancel_cases": 2, "passed": 15, "nodefree_child": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/display_session_probe --self-check
{"version":1,"ok":true,"network":false}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn5250_session_live.py
....
----------------------------------------------------------------------
Ran 4 tests in 0.002s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/tn3270_session_probe --self-check
{"ok":true,"scenario":"self_check","basic_tcp":true,"extended_tls":true,"query_reply":true,"edit_and_aid":true,"local_close":true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn3270_probe.py target/debug/examples/tn3270_session_probe
.......
----------------------------------------------------------------------
Ran 7 tests in 0.243s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/vt_session_probe --self-check
{"local_close":true,"ok":true,"ordered_reply":true,"replay":true,"scenario":"self_check","tcp":true,"trace":true,"user_input":true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_vt_probe.py target/debug/examples/vt_session_probe
.....
----------------------------------------------------------------------
Ran 5 tests in 0.526s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/printer_session_probe --self-check
{"version":1,"ok":true,"loopback":true,"report":true,"reply_flushed":true,"closed":true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
{"version":1,"ok":true,"display":true,"printer":true,"trace":true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
libEGL warning: DRI3 error: Could not get DRI3 device
libEGL warning: Ensure your X server supports DRI3 to get accelerated rendering
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 19 本)
```

## 未検証の穴（skip / 環境不足）

- 本workは報告方式の変更であり、実機接続・Windows GUI・IME・性能等の新規測定は実施していない。製品受入の証拠はsource_revisionで特定した既存記録を本文照合したもので、棚卸しによる値の変化を新機能完成と扱わない
- 残りは未検証32、未実装27、範囲不明3経路。OS入力・HPT UI取得・関連プリンター失敗・実機変更系・製品ホストサービス・ツール連携・自動出力・性能・配布等を台帳へ保持した
- このwork自体は製品の受入経路を新完了にしていない。初版公表の比較元との差は0
