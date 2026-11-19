# 検証 — TN5250拡張グリッド罫線

## T1

LinuxとWindowsネイティブでTN5250の `client,printer` と全ターゲットを実行し、各34バイナリ・450件、失敗とignoredは0件でした。WDSF宣言長の境界、0x54の既存入力、D9/5Fの直後に置いた文字、異常な構造後の以前の画面を確認しました。D9/5Fの直後の文字を検査する試験は変更前に `InvalidOrder` で失敗し、分離後に成功しました。

## T2

TN5250の `client,printer` と全ターゲットはLinux・Windowsネイティブで各34バイナリ・456件が成功しました。八つのminor、短い構造、色と線種、矩形と個別消去、同寸のクリアとサイズ変更、先行命令や先行minorを破棄する異常系、保持と作業の上限を確認しました。

サイズ変更時の罫線破棄を外した変異で `gui_removal_and_same_size_clear_preserve_grid_but_resize_releases_ownership` が失敗し、復元後に成功しました。

## T3

TN5250の `client,printer` と全ターゲットはLinux・Windowsネイティブで各34バイナリ・460件が成功しました。公開画面の罫線の所有と作業予算、通常保存と復帰、メッセージ行の両順の拒否、SysReqの退避中に受けた描画が復帰後に適用されることを確認しました。罫線をすべて消した後で、旧来のnative保存と復帰を完了できました。

候補の内部退避と罫線の共存検査を外した変異では `message_row_saves_cannot_mix_with_a_grid_in_either_order` が失敗し、復元後に成功しました。

## T4

Linux・WindowsネイティブのTN5250 `client,printer` と全ターゲットは各35バイナリ・464件が成功しました。LinuxのClippyも通過しました。公開画面の罫線をACSの可視面の位置へ投影し、CCSID939で95・85・同寸と異寸を照合しました。隣接する辺の上下・左右で2つの色と線種、片側のminor消去・矩形消去、同寸クリア、最後の四隅を試しました。ACSの左右の独立再測定はF9と `verification/acs-grid.json` に記録しました。

公開表示セッションで罫線、UnicodeのA、入力欄を同じ画面に表示しました。SysReqを選んだときは専用理由で拒否し、セッションを維持してローカル終了しました。

## T5

LinuxとWindowsネイティブで `--no-default-features --all-targets` は各33バイナリ・398件が成功しました。Node.js無しPATHで公開 `replay_session_probe` を実行し、合成画面の文字・罫線・色・線種が揃うことを確認しました。プリンターと通信診断も同じ起動で確認できました。証跡は `verification/t5-public-probe.json` です。

## 正式テスト

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1085 | 1083 |
| workspaceのclient・printer featureと全ターゲット | 1435 | 1433 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 517 | 515 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ6068件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t5-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACSを直読し、旧実機記録・新規JVMの二経路・独立Rust公開面でD9/60・61、位置・長さを照合 |
| AC2 | pass。全minor、継承・明示値、一方向・四辺、矩形消去、重なりと独立、文字・Unicode・欄 |
| AC3 | pass。通常・代替の同寸・異寸、0x5F、個別消去、WEC・SysReq、通常保存への復帰を確認 |
| AC4 | pass。途中末尾、長さ、位置、反復、保持と作業の境界、先に受けた命令を公開しない候補 |
| AC5 | pass。両OSの通常feature・client、Node.js無し再実行・公開入口、合成の文字と罫線 |

今回の作業ホストでは罫線を発行する専用DSMの実機条件を確認していません。旧実機のACS記録と新規の原典合成測定を区別しています。罫線付きの保存・復帰、拡張広告、窓などのGUI構造とTauri描画は後続です。macOS実機は未確認です。

### 起動確認

```text
smoke: 20261119-native-tn5250-grid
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
Ran 21 tests in 3.705s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.415s

OK
....
----------------------------------------------------------------------
Ran 4 tests in 0.035s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

Windowsの最初の正式実行はWSLの接続タイムアウトでコンパイラ起動前に終了しました。Windows実行経路を再確認し、同一コミットで最初から再実行した結果を採用しました。
