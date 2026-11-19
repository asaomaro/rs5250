# 検証結果 — TN5250スクロールバー

## T1

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各544件、失敗とignored 0。LinuxのClippyも成功した。独立バーの縦・横の物理セル、公開方向、つまみ、範囲、CCSID 37/939、24×80・27×132のフラット端とFFT仮欄、閉じたWDSFマイナー、標準・GUI欄の上限、公開snapshotの欄数を検証した。FFT仮欄の条件を除くと末端試験が失敗し、復元後に通過した。N5SFを有効にするT6までは独立バーを含む保存の入力を明示エラーにする。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各547件、失敗とignored 0。LinuxのClippyも成功した。D9/5BのSBA一致、付属の公開と専用READからの解除、親の量の保持を検証した。両CCSIDでD9/53とD9/50の双方向の包含、窓の内外、窓の右属性、SOH/CFT/D9/5F、消えたバーの物理セルを確認した。付属登録の検査を外す変異で回帰試験が失敗し、復元後に成功した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各549件、失敗とignored 0。LinuxのClippyも成功した。標準欄・独立バー・選択親・専用付属バーの全欄・変更READ、4バイトの負の量、定義順とSBAを照合した。独立と付属専用のMDTは全件解除と非バイパス解除を区別し、量は維持する。専用付属MDTの条件を外す変異で回帰試験が失敗し、復元後に成功した。

## T4

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各552件、失敗とignored 0。LinuxのClippyも成功した。F3の縦横、両矢印とページ、つまみ、端、0x40のカーソル移動有無、施錠と必須入力、版付き公開クリックを確認した。横方向はD9/DAを既存AID経路で処理した。左方向を縦AIDに戻す変異で回帰試験が失敗し、復元後に成功した。

## T5

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各554件、失敗とignored 0。LinuxのClippyも成功した。F4・F5・F10・F15の両方向、端、実位置の確認、無移動、連続ドラッグでの符号付き量、付属の専用MDTと親の独立、バーだけの描画を検証した。符号付き量を絶対値に置く変異で回帰試験が失敗し、元へ戻して成功した。

## T6

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各558件、失敗とignored 0。LinuxのClippyも成功した。負の量とつまみ、独立・選択・標準の混成順、付属の登録解除と専用MDT、SysReqの同SBAと移動、領域内の物理保存と領域外の再描画の違いを確認した。借用段階の短縮・不正値・保持上限を試験した。混成順の復帰を抜く変異で回帰試験が失敗し、元へ戻すと通過した。独立・付属の保存の一時ガードを解除した。

## T7

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各558件、失敗とignored 0。LinuxのClippyも成功した。公開TCPで版の拒否、クリック、連続ドラッグの正負量、N5SF復帰後の同じ4バイトを確認した。Node.jsをPATHから外した両OSの再生で罫線、窓、選択欄、独立横バーの復帰を確認した。結果はverification/t7-public-probe.json。

## 正式テスト R1

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1179 | 1177 |
| workspaceのclient・printer featureと全ターゲット | 1529 | 1527 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 611 | 609 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ6632件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t7-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACS原典とCCSID 37・939の合成観測で縦・横バー、AID、READ、登録と物理面の境界を照合。D9/5BとD9/59の移行元実機記録を参照 |
| AC2 | pass。独立・付属の登録、物理位置、つまみ、窓と属性、全画面・部分の往復を照合 |
| AC3 | pass。縦横のクリック・ドラッグ、AID、独立・付属MDT、符号付き量、版付き公開入力を照合 |
| AC4 | pass。WDSFの形とsense、後続停止、候補・保持上限、クリアとSysReq、N5SFの原子性 |
| AC5 | pass。両OSの通常およびclient・printer、Node.js無し再実行、TCPでクリック・連続ドラッグを送り、負のREADを復帰後に比較する公開セッション |

今回の専用DSMのIBM iでの発行は未確認です。ACSとRustの照合は合成対向で、旧実機記録を根拠に参照しました。拡張機能の申告とTauri上のドラッグ・描画は後続です。macOS実機は未確認です。

### 起動確認

```text
smoke: 20261119-native-tn5250-scrollbar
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
Ran 21 tests in 1.577s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.047s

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

R1後のACS追加観測F18〜F20で3件の差が見つかり、T8・T9を追加した。R1の両OSの集計はverification/formal-r1-linux.jsonとverification/formal-r1-windows.jsonに保存した。

## T8

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各559件、失敗とignored 0。LinuxのClippyも成功した。画面末尾のFFT未登録でも物理面を描くことを2つの画面寸法で確認した。修正前は対象8セルがすべて0で回帰試験に失敗し、修正後に通過した。

## T9

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各561件、失敗とignored 0。LinuxのClippyも成功した。部分復帰のバーの同位置ドラッグは描画だけを更新し、行をまたぐ横ドラッグは左方向のD9と量100を返した。修正前は同位置のつまみが空のまま、行またぎは右方向のDAと量192となる失敗を別々に確認した。

## 正式テスト R2

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1182 | 1180 |
| workspaceのclient・printer featureと全ターゲット | 1532 | 1530 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 614 | 612 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ6650件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t7-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACS原典とCCSID 37・939の合成観測で縦・横バー、AID、READ、登録と物理面の境界を照合。D9/5BとD9/59の移行元実機記録を参照 |
| AC2 | pass。独立・付属の登録、物理位置、つまみ、窓と属性、全画面・部分の往復を照合 |
| AC3 | pass。縦横のクリック・ドラッグ、AID、独立・付属MDT、符号付き量、版付き公開入力を照合 |
| AC4 | pass。WDSFの形とsense、後続停止、候補・保持上限、クリアとSysReq、N5SFの原子性 |
| AC5 | pass。両OSの通常およびclient・printer、Node.js無し再実行、TCPでクリック・連続ドラッグを送り、負のREADを復帰後に比較する公開セッション |

今回の専用DSMのIBM iでの発行は未確認です。ACSとRustの照合は合成対向で、旧実機記録を根拠に参照しました。拡張機能の申告とTauri上のドラッグ・描画は後続です。macOS実機は未確認です。

### 起動確認

```text
smoke: 20261119-native-tn5250-scrollbar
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
Ran 21 tests in 1.694s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.050s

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
