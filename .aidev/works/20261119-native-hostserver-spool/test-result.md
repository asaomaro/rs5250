# 検証記録

## T1。強いスプールIDとQGY一覧

`cargo test -p ts5250-hostserver --features client --all-targets --offline --locked` はLinuxとWindowsネイティブで各900件、各63バイナリ、失敗・無視0件。追加5件は完全修飾IDの暦・時計と先頭のゼロ、既定の所有者、92バイトの絞り込み、136バイトの行、2ページと上限、拒否した行の非採用、閉鎖、特殊値の受付前拒否を確認した。LinuxのClippy全ターゲットと独立点検は指摘0件。

## T2。NetPrintの初期交渉

LinuxとWindowsネイティブのhostserver回帰試験が各907件通過し、各63バイナリ、失敗・無視0件。追加7件に初期3往復、CP/属性の不正範囲と重複、異なる相関とアクション、後続フラグ、未知CCSID、言語28、誤サービス、取消と期限が含まれる。LinuxのClippy全ターゲットと独立点検は指摘0件。LinuxのNode.js無しPATHでPrint初期交渉を実機の新規接続2回で実行し、双方でCCSID 273の選択とローカル終了を確認した。 `verification/native-print-bootstrap.json`

## T3。スプール属性・本文・SCS

LinuxとWindowsネイティブでhostserver回帰試験が各917件通過した。各63バイナリで失敗・無視0件。スプール用の追加試験は各10件。

固定対向は完全修飾ID、同じハンドルの開設・取得・閉鎖、属性の明示参照、短いRC0からRC18とEOFへの遷移、正の読取り回数と本文およびwire上限、既知の接続制限、閉鎖拒否・不明・取消、空の終端とSCSの別予算・途中命令を確認した。属性または本文が構造上不正なら、既知のハンドルの閉鎖確認後も接続を再利用しない。

隔離したソースで構造不正後の接続返却を再び許し、未知属性を再び破棄すると、単独属性取得、本文取得、未知属性参照の3件がそれぞれ失敗した。通常ソースでは同じ合成対向10件が通過した。独立点検は2件を修正し、再点検は0件。Linuxの全ターゲットClippyと既定featureのコンパイルが通過した。

## T4。応答待ち、明示返信と削除

LinuxとWindowsネイティブで各923件、各63バイナリが通過した。失敗・無視は0件。

固定対向6件で、CP13と必須属性、RC14の空応答、破棄後に改めて取得したトークンでの返信、CP13とCP8の順序、引用符とASCII大文字化、文字コード・NUL・長さによる未送信、完全修飾した削除、拒否と送達不明、取消後の切断を確認した。返信トークンが二度使えないことを含むclient featureのdoctest 71件がLinuxで通過した。Linuxの全ターゲットClippyは警告0件。独立点検は指摘0件。副作用がある要求は固定対向だけに送った。

## T5。ビルド済みprobeと両OS実機

LinuxとWindowsネイティブのhostserver回帰は各929件、各63バイナリ、失敗・無視0件。追加6件は準備済み出力枠、後続ビット付きREADの拒否、独立TCP対向を通すコンパイル済みprobeの正常系・別ユーザー・待ちメッセージあり・32 KiB超過。Node.js無しPATHの既存ProgramハーネスはPython契約が各25件通過した。Linuxの全ターゲットClippy、独立点検は指摘0件。

Native実機の初回はREADフラグを受け入れず、1回で反復を停止した。ACSの高位・直接2経路各2回を再確認し、RC0とEOFのRC19の双方に `0x40000000` があり、後続ビットは立たないことを確認して修正した。ACSの送信順を `NPDataStream::write` で確認して、返信のCP順序も修正した。隔離コピーでREADのフラグを再び拒否し、返信CPを逆順へ戻すと、固定対向の本文1件と返信3件が失敗した。現行ソースで同じ検証が通過した。

Node.js無しPATHで、LinuxとWindowsネイティブの新規ワーカー各2回が、認証ユーザー自身の完全修飾SCS 1件について、一覧閉鎖、属性と待ちメッセージ無し、本文・EOF、スプール閉鎖、作成ジョブCCSIDの論理ページ復号、Printのローカル終了を確認した。受信サイズは全回1〜4 KiB。 `verification/native-linux-spool.json` `verification/native-windows-spool.json`

実機の正の待ちメッセージ、返信と削除、実機TLS、物理印刷は未確認。未確認の結果は固定対向の通過から補わない。

## 正式テスト R1

製品ソースは `8f9d64e`。Cargoでは延べ5,046件が通過し、失敗と無視は0件。コンパイル済み成果物の再実行は各OSで63バイナリ。実機は同じ製品ソースで確認したT5の各2回を照合した。 `verification/formal-test-r1.json`

| 構成 | Linux | Windowsネイティブ |
|---|---:|---:|
| 既定feature・全ターゲット | 545 | 545 |
| client feature・全ターゲット | 929 | 929 |
| コンパイル済み成果物をNode.js無しで直接実行 | 929 | 929 |
| 既定feature doctest | 49 | 49 |
| client feature doctest | 71 | 71 |

両OSでhostserver examplesのビルド、全ターゲットClippy、Node.js無しPATHのPython契約各25件が通過した。Linuxではworkspaceおよび起動用examplesのビルドとfmtが通過した。起動確認は既存のProgram probe self-checkとPython契約からスプールの準備・出力契約も検査する。スプールの通常起動はコンパイル済みprobeの固定対向と実機で確認した。

### 受け入れ基準ごとの判定

- AC1 pass。確定したQGY行と完全修飾ID、絞り込み・続き・上限・正しい相関の閉鎖を固定対向で確認し、自分の一覧と閉鎖を両OS実機で確認。
- AC2 pass。属性と本文を同じ完全修飾IDで取得。実機で短い本文に続くEOFと閉鎖を確認し、部分・上限・不正構造・取消・閉鎖拒否を固定対向で検査。
- AC3 pass。実機のSCSを作成ジョブCCSIDで論理ページへ復号。空・途中・CCSID不明・未対応形式とSCSの独立予算を固定対向で確認。
- AC4 pass。実機で応答待ち無し。固定対向で正の応答待ちと同じ接続の消費型トークン、返信・削除の明示結果および再送がないことを確認。
- AC5 pass。ACS 2経路各2回とLinux・Windows各2回の実機、両OSのビルド済みNode.js無し起動、診断と証跡の秘匿を確認。

### 失敗の証跡

このラウンドでは失敗が発生していない。実装中に判明したREADフラグの差異と退行注入の結果はT5に記録した。

### 起動確認

```text
smoke: 20261119-native-hostserver-spool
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
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 9, "cancel_cases": 2, "passed": 15, "nodefree_child": true}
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
.........................
----------------------------------------------------------------------
Ran 25 tests in 1.682s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.059s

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

### 未検証の穴

WindowsネイティブとLinuxの両方で正の待ちメッセージ・返信・削除を固定対向で検証した。実機ではこれらの成立とTLS、物理印刷を確認していない。上位アプリの公開経路と権限の結線は親のアプリ統合に引き継ぐ。

## T6。正式レビュー R1の修正

LinuxとWindowsネイティブのhostserver回帰は各933件、各63バイナリで失敗・無視0件。単独属性の確定拒否と不正拒否、本文中の不正拒否と同一会話での一度の閉鎖、拒否に付いた開設ハンドルの非採用、受信予算超過後の退役を4件増やした。既存閉鎖試験は、壊れたCPF診断を確認済み拒否へ分類せず、EOFを保持する経路を追加した。LinuxのPrint対象28件、全ターゲットClippy、独立点検は通過した。

隔離コピーで診断検証と予算超過時の退役を外すと、単独属性、READ、開設、閉鎖、予算超過の5件が失敗した。通常ソースでは5件を含む対象全件が通過した。

## 正式テスト R2

製品ソースは `2e68741`。Cargoでは延べ5,062件が通過し、失敗と無視は0件。コンパイル済み成果物の再実行は各OSで63バイナリ。実機は同じ製品ソースで両OSの新規実機を各2回実行した。 `verification/formal-test.json` `verification/native-linux-spool-r2.json` `verification/native-windows-spool-r2.json`

| 構成 | Linux | Windowsネイティブ |
|---|---:|---:|
| 既定feature・全ターゲット | 545 | 545 |
| client feature・全ターゲット | 933 | 933 |
| コンパイル済み成果物をNode.js無しで直接実行 | 933 | 933 |
| 既定feature doctest | 49 | 49 |
| client feature doctest | 71 | 71 |

両OSでhostserver examplesのビルド、全ターゲットClippy、Node.js無しPATHのPython契約各25件が通過した。Linuxではworkspaceおよび起動用examplesのビルドとfmtが通過した。起動確認は既存のProgram probe self-checkとPython契約からスプールの準備・出力契約も検査する。スプールの通常起動はコンパイル済みprobeの固定対向と実機で確認した。

### 受け入れ基準ごとの判定

- AC1 pass。確定したQGY行と完全修飾ID、絞り込み・続き・上限・正しい相関の閉鎖を固定対向で確認し、自分の一覧と閉鎖を両OS実機で確認。
- AC2 pass。属性と本文を同じ完全修飾IDで取得。実機で短い本文に続くEOFと閉鎖を確認し、部分・上限・不正構造・取消・閉鎖拒否を固定対向で検査。
- AC3 pass。実機のSCSを作成ジョブCCSIDで論理ページへ復号。空・途中・CCSID不明・未対応形式とSCSの独立予算を固定対向で確認。
- AC4 pass。実機で応答待ち無し。固定対向で正の応答待ちと同じ接続の消費型トークン、返信・削除の明示結果および再送がないことを確認。
- AC5 pass。ACS 2経路各2回とLinux・Windows各2回の実機、両OSのビルド済みNode.js無し起動、診断と証跡の秘匿を確認。

### 失敗の証跡

このラウンドでは失敗が発生していない。R1のレビュー指摘と修正はT6および `review.md` に記録した。

### 起動確認

```text
smoke: 20261119-native-hostserver-spool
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
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 9, "cancel_cases": 2, "passed": 15, "nodefree_child": true}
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
.........................
----------------------------------------------------------------------
Ran 25 tests in 1.703s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.057s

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

### 未検証の穴

WindowsネイティブとLinuxの両方で正の待ちメッセージ・返信・削除を固定対向で検証した。実機ではこれらの成立とTLS、物理印刷を確認していない。上位アプリの公開経路と権限の結線は親のアプリ統合に引き継ぐ。
