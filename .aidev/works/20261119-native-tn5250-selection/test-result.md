# 検証結果 — TN5250拡張選択欄

## T1

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各515件、失敗・ignored 0。Linuxの同対象Clippyも成功。公開選択肢の本文は物理セルに含まれる秘匿結果を参照し、内部のダミー・退役欄・オペランドをコピーしない。標準欄と付属の合算上限、公開カーソル参照、元の状態と候補の別予算、SysReqに取り込まない選択欄を確認した。私有選択欄の保持量を除く変異で回帰試験が失敗し、元に戻すと通過した。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各520件、失敗・ignored 0。Linuxの同対象Clippyも成功した。選択肢・種別・付属、先行効果付きのsense、窓の型照合と選択欄の寿命を検証した。CCSID 37/939、24×80・27×132で右端の許容と否定応答を合成ACSのF17と照合した。Workingを0にした回帰で、共通件数を超過した命令がWorkingを消費する前に件数のエラーになることを確認した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各524件、失敗・ignored 0。Linuxの同対象Clippyも成功した。F9・F18のラベル・指示子・メニュー線・ボタン・付属バーと、SOH/CFT、D9/58、D9/5Fの物理面を比較した。合成DDS罫線とボタン枠が同じ位置にあっても、ホストの色・線種が維持される。非表示属性0x27を適用しない変異では公開本文の回帰が失敗し、元に戻すと通過した。

## T4

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各529件、失敗・ignored 0。LinuxのClippyも成功した。CCSID 37/939の各起点でF19の矢印を比較し、F20のホスト初期カーソル、標準欄と選択欄のTab、単一選択、画面版の拒否、施錠、F16のバーの端と量を検証した。選択肢指定の0xD9を既存の保留・READ送信経路で観測した。旧AID制限を戻す変異で回帰は失敗し、元へ戻すと通過。選択結果のREAD本体はT5で扱う。

## T5

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各533件、失敗・ignored 0。LinuxのClippyも成功した。F21の標準・選択・標準の順、付属バーの全欄READとMDT READ、F22のWCC変更欄解除を確認した。auto-enterは返信に載った欄だけを生成成功後に解除し、MDTと物理本文を維持する。選択状態の解除を省く変異で回帰試験が失敗し、元へ戻すと通過した。

## T6

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各539件、失敗・ignored 0。LinuxのClippyも成功した。N5SFの全件・部分復帰、混成READ順、領域外の本文、退役欄、上限の一致・1バイト不足、末尾の切断と不正値、保留中のホストAIDを確認した。F13と同じSBA・異なるSBAでSysReq中の復帰と解除を検証した。F23はCCSID 37/939の2起点でWECの重なりとネット復帰を照合した。保存した順序を無視する変異で回帰試験が失敗し、元へ戻すと通過した。

## T7

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各539件、失敗・ignored 0。LinuxのClippyも成功した。公開TCPセッションの合成相手で、版付き選択、古い画面版の拒否、標準欄・選択欄・標準欄のREAD応答と保存復帰を確認した。復帰の前後で同じREADバイトを得た。Node.jsをPATHから外した両OSの公開再生で、文字・罫線・窓・選択欄と復帰後の公開入力を確認した。数値と出力は `verification/t7-public-probe.json`。

## 正式テスト R1

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1160 | 1158 |
| workspaceのclient・printer featureと全ターゲット | 1510 | 1508 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 592 | 590 |
| hostserverのdoctest | 49 | 49 |

初回の正式テストは既定・任意feature・Node.js無し再実行の延べ6518件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t7-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACS原典、CCSID 37と939の反復、移行元の実機経路で選択欄・種類・型・ホスト応答の境界を照合 |
| AC2 | pass。現役欄と公開フォーカス、選択状態、本文位置、非表示属性、全画面・部分の往復を照合 |
| AC3 | pass。キー、選択状態とAID、混成READ、付属バーと版付き公開入力を照合 |
| AC4 | pass。WDSFの形とsense、後続停止、候補・保持上限、クリアとSysReq、N5SFの原子性 |
| AC5 | pass。両OSの通常およびclient・printer、Node.js無し再実行、TCPの混成READを復帰の前後で比較する公開セッション |

今回の専用DSMのIBM iでの発行は未確認です。ACSとRustの照合は合成対向で、旧実機記録を根拠に参照しました。独立スクロールバー、ドラッグ、拡張機能の申告とTauri描画は後続です。macOS実機は未確認です。

レビューR1の2件により再実装と正式検証の再実行へ差し戻した。

### 起動確認 R1

```text
smoke: 20261119-native-tn5250-selection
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
Ran 21 tests in 1.811s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.046s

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

## T8

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各540件、失敗とignored 0。LinuxのClippyも成功した。F24の24×80・27×132で、最下行と二段の区切り、右端の平面内の跨ぎ、否定応答0x10050112、区切りが描かれる絶対行を比較した。修正前の回帰はsenseの不在で失敗し、修正後に通過した。

## T9

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各542件、失敗とignored 0。LinuxのClippyも成功した。F25の37/939でErase Inputの選択解除、元のMDTあり・なし、Homeへ戻る前の0xD9送信、SysReqの一時表およびネット復帰後のREADを確認した。回帰は修正前に選択状態を保持して失敗し、修正後に通過した。

## 正式テスト R2

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1163 | 1161 |
| workspaceのclient・printer featureと全ターゲット | 1513 | 1511 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 595 | 593 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ6536件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t7-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACS原典、CCSID 37と939の反復、移行元の実機経路で選択欄・種類・型・ホスト応答の境界を照合 |
| AC2 | pass。現役欄と公開フォーカス、選択状態、本文位置、非表示属性、全画面・部分の往復を照合 |
| AC3 | pass。キー、選択状態とAID、混成READ、付属バーと版付き公開入力を照合 |
| AC4 | pass。WDSFの形とsense、後続停止、候補・保持上限、クリアとSysReq、N5SFの原子性 |
| AC5 | pass。両OSの通常およびclient・printer、Node.js無し再実行、TCPの混成READを復帰の前後で比較する公開セッション |

今回の専用DSMのIBM iでの発行は未確認です。ACSとRustの照合は合成対向で、旧実機記録を根拠に参照しました。独立スクロールバー、ドラッグ、拡張機能の申告とTauri描画は後続です。macOS実機は未確認です。

### 起動確認 R2

```text
smoke: 20261119-native-tn5250-selection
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
Ran 21 tests in 1.745s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.049s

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
