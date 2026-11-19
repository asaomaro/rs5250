# 検証 — TN5250の画面印刷と拡張画面制御

## T1

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各654件、LinuxのClippyが通過した。追加5件で行0、内部行、132桁の符号なし罫線長、右端、NLS、選択ボタン・ポインターとDDS罫線の重なり、返信の予算超過によるロールバックを確認した。実装前はマーカーとNLSがある行のどちらの回帰でも罫線長が0だった。

## T2

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各656件、LinuxのClippyが通過した。合成GDSの0x22で、両寸法のSOH指定行と最終行、先行IC、直後の0x62、ACK・Reset後の物理桁、逆順桁の拒否をF5と照合した。追加2件はいずれも既存処理で通過した。

## T3

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各658件、LinuxのClippyが通過した。追加2件でホストIC・MC、ローカルのTabと位置指定、継続欄の両段、実効属性の画面READ、元の属性への復帰と非表示欄のマスクを確認した。導入前はFCW 0x89がUnsupportedFeatureだった。中間実装では既存の9606 Work境界で通常描画が失敗した。既存の欄検査内で強調宣言を検出し、強調欄の無い画面の検査を元の費用に戻した。

## T4

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各661件、公開入口のdisplay_session_probe各3件、LinuxのClippyが通過した。追加3件でI/O強調欄の非表示、上下の入口座標、左右の欄境界、継続欄の頭と入口、WECのICとResetをまたぐ強調と移動を確認した。導入前はホストとローカル移動の両方が生の入口座標を公開した。F13のACS追加28件を独立実行で照合した。

## T5

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各664件、LinuxのClippyが通過した。追加3件で両寸法の全・部分復帰、D9/55拡張との併存、範囲・重複・アンカーの不一致の拒否と原子性、SysReqと元の列、実効属性を確認した。ネットワークのフォーカス復帰を外すと、カーソル非表示の検査が失敗した。

## T6

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各665件、LinuxのClippyが通過した。公開TCPでFCW 0x89への入力と画面の版、0x22のICと後続READ、古い版のACK拒否、現在の版の解除、ネットワーク復帰、0x66/68/6A/6Cの実効属性と罫線を検証した。公開再生は両OSでNode.jsを外したPATHで実行し、復帰した罫線と強調欄とTelnetのFFを含む返信全体が一致した。結果は `verification/t6-public-probe.json` に記録した。

最初の合成TCPでは文書化済みのD9/50の予約バイトを1つ書き落とし、`Failure(Display(Truncated { offset: 38 }))` で閉じた。最初の再生ではホストの入力が尽きてもクライアントの終了を要求するShutdownを末尾に置いたため、公開プローブが期限で失敗した。予約バイトとホストEOFを再現する設定に修正し、両OSで再実行した。

## 正式試験 R1

Linuxは直列、Windowsネイティブは通常構成で全体を実行しました。

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1286 | 1284 |
| workspaceのclient・printer featureと全ターゲット | 1636 | 1634 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 718 | 716 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ7274件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t6-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACS原典と両寸法・CCSIDの測定、0x66/68/6A/6C、行0と最終行、罫線とGUIの合成、NLSとTelnetの継続を確認 |
| AC2 | pass。SOHの行、窓向けWEC 0x22のICと後続命令、ACKとResetによる復帰を確認 |
| AC3 | pass。FCW 0x89、入力専用欄の非表示と移動、実効属性、全・部分保存とSysReqでの復帰、秘匿を確認 |
| AC4 | pass。既存の拡張窓、選択欄、スクロール、継続欄、マウスと能力申告前の各経路を両OSで確認 |
| AC5 | pass。LinuxとWindowsネイティブの公開TCPおよびNode.jsを除いた公開再生 |

現在のPUB400専用DSMとmacOS実機は未確認です。D9/70の能力申告と実WebViewの入力経路は親T10-18で追跡します。

### 失敗の証跡

正式試験のこのラウンドでは失敗が発生していません。

### 起動確認

```text
smoke: 20261119-native-tn5250-screen-controls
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
Ran 21 tests in 3.700s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.291s

OK
....
----------------------------------------------------------------------
Ran 4 tests in 0.013s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

## T7

LinuxとWindowsネイティブでTN5250 client・printerの全ターゲット各667件が通過した。LinuxのClippyが通過した。両寸法でIC・ローカル移動により前後の桁から選択し、それぞれ全・部分保存の復帰を通して上キーが元の桁を使うことを確認した。左と右の境界も別ケースで確認した。ACSの追加32件はF14を参照。

### 修正前の失敗

```text
$ cargo test -p ts5250-tn5250 --features client,printer --lib datastream::saved::highlight --offline --locked
running 5 tests
test datastream::saved::highlight::tests::hidden_io_horizontal_exits_use_acs_screen_edge_positions ... FAILED
test datastream::saved::highlight::tests::io_adjacent_entry_survives_network_restores ... FAILED
test datastream::saved::highlight::tests::sysreq_restores_the_saved_focus_and_keeps_the_entry_column ... ok
test datastream::saved::highlight::tests::malformed_highlight_tail_is_rejected_before_using_its_field_metadata ... ok
test datastream::saved::highlight::tests::full_and_partial_network_saves_keep_the_actual_io_entry_column ... ok

failures:

---- datastream::saved::highlight::tests::hidden_io_horizontal_exits_use_acs_screen_edge_positions stdout ----

thread 'datastream::saved::highlight::tests::hidden_io_horizontal_exits_use_acs_screen_edge_positions' (2585915) panicked at crates/tn5250/src/datastream/saved/highlight.rs:339:17:
assertion `left == right` failed
  left: 1919
 right: 1918
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- datastream::saved::highlight::tests::io_adjacent_entry_survives_network_restores stdout ----

thread 'datastream::saved::highlight::tests::io_adjacent_entry_survives_network_restores' (2585916) panicked at crates/tn5250/src/datastream/saved/highlight.rs:300:21:
assertion `left == right` failed
  left: 87
 right: 88


failures:
    datastream::saved::highlight::tests::hidden_io_horizontal_exits_use_acs_screen_edge_positions
    datastream::saved::highlight::tests::io_adjacent_entry_survives_network_restores

test result: FAILED. 3 passed; 2 failed; 0 ignored; 0 measured; 388 filtered out; finished in 0.03s
```

## 正式試験 R2

Linuxは直列、Windowsネイティブは通常構成で全体を実行しました。

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1288 | 1286 |
| workspaceのclient・printer featureと全ターゲット | 1638 | 1636 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 720 | 718 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ7286件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t6-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACS原典と両寸法・CCSIDの測定、0x66/68/6A/6C、行0と最終行、罫線とGUIの合成、NLSとTelnetの継続を確認 |
| AC2 | pass。SOHの行、窓向けWEC 0x22のICと後続命令、ACKとResetによる復帰を確認 |
| AC3 | pass。FCW 0x89、入力専用欄の非表示と移動、実効属性、全・部分保存とSysReqでの復帰、秘匿を確認 |
| AC4 | pass。既存の拡張窓、選択欄、スクロール、継続欄、マウスと能力申告前の各経路を両OSで確認 |
| AC5 | pass。LinuxとWindowsネイティブの公開TCPおよびNode.jsを除いた公開再生 |

現在のPUB400専用DSMとmacOS実機は未確認です。D9/70の能力申告と実WebViewの入力経路は親T10-18で追跡します。

### 失敗の証跡

正式試験のこのラウンドでは失敗が発生していません。

### 起動確認

```text
smoke: 20261119-native-tn5250-screen-controls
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
Ran 21 tests in 1.561s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.045s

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
