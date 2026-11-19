# 検証結果 — TN5250継続欄の操作

## T1

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各580件が通過した。失敗とignoredは0。LinuxのClippyも通過した。新規回帰試験は、修正前にEndが先頭区間へ留まるため失敗し、修正後に昇順・逆SBA・未完の鎖、両画面寸法、物理矢印、Tab・BackTabを通過した。既存の縮約幅、窓とDBCSの移動試験も通過した。

## T2

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各583件が通過した。失敗とignoredは0。LinuxのClippyも通過した。最初の2試験は実装前に継続欄の編集が拒否されて失敗した。実装後にSBCSの連結挿入・Backspace・READ、逆SBAにおける情報保護、末尾の自動完了とAIDを確認した。F11の再SFは局所の符号位置と保護に対する打鍵・Deleteを確認した。

## T3

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各587件。失敗とignoredは0。LinuxのClippyを通過した。新規4件でOpenの上書き・挿入・削除、SO/SI・デッド桁、最終NULと空白、逆SBA、返送長の範囲外拒否、F12の次区間の保護とカーソルを確認した。最初の2件は継続欄の編集が対応前に拒否され、実装後に通過した。

## T4

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各590件が通過した。失敗とignoredは0。LinuxのClippyも通過した。修正前はOnly・Pure・Eitherの編集入口が拒否された。追加の三件でペアとガードを保つ区間編集、Onlyの自動AIDと退出待ち、Eitherの独立したモード切替、逆SBAでペアを失う場合の拒否を確認した。

## T5

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各594件が通過した。失敗とignoredは0。LinuxのClippyも通過した。実装前の2件は継続欄の消去と制御キーの入口で拒否された。実装後の追加4件で逆SBAを含むEOFとErase Input、Field Exit・Field−、SBCSとOnlyのDup、後続区間へのField Mark、短いEitherのガードとDBCSのHome桁を確認した。

## T6

LinuxとWindowsネイティブのTN5250 client・printer全ターゲット各594件が通過し、失敗とignoredは0件でした。LinuxのClippyも通過しました。両OSの公開TCPでCCSID 37・939、独立欄を挟む3区間への入力、古い世代の拒否、Enterの先頭SBAと連結した生バイト、施錠中の入力拒否、SAVE/CU/RESTORE後の同一READを検証しました。Node.jsなしの合成再生では保存・復帰後の版つきカーソル移動、打鍵、完全なAIDの返信、施錠解除、選択操作と正常なtrace終端を確認しました（verification/t6-public-probe.json）。

## 正式試験

Linuxは直列、Windowsネイティブは通常構成で全体を実行しました。

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1215 | 1213 |
| workspaceのclient・printer featureと全ターゲット | 1565 | 1563 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 647 | 645 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ6848件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の12コマンドが成功しました。公開入口は両OSで `verification/t6-public-probe.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACSをCCSID 37・939と両寸法・別SBAで反復し、区間移動、End、物理カーソルを照合 |
| AC2 | pass。SBCSの入力・挿入・削除・消去・制御キーと、先頭SBA・MDT・AIDの連結返信 |
| AC3 | pass。DBCS Open・Only・Pure・Either、SO/SIとガード、ペア・容量を保つ編集 |
| AC4 | pass。逆SBAと再SF、保護・欄境界、資源制限、修正済み値と拒否のトランザクション |
| AC5 | pass。CCSID 37・939の公開TCPとNode.js無し再生を両OSで確認 |

専用DSMの現在のPUB400での発行は未確認です。通常のPUB400端末接続は前workで2回通過しています。語送りと複合Unicodeは親T10-15-3、能力申告はT10-18で追跡します。macOS実機は未確認です。

### 起動確認

```text
smoke: 20261119-native-tn5250-continued-input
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
Ran 21 tests in 1.661s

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
