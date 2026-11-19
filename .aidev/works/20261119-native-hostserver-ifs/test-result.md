# 検証記録

## T1。正確パスとFile交換属性

LinuxとWindowsネイティブで各940件、各63バイナリ、失敗・無視0。LinuxとWindowsの対象追加7件、LinuxのClippy全ターゲットと既定featureのコンパイルも通過した。

固定対向は、ACSと同じ4種類のVRM提示、実機と同じ水準24・パスCCSID 1200、相手上限1 GiBとローカル上限の両方を照合した。不正なサービス、未提示CCSID、対応していない61952、POSIX戻り値のフラグ、不正CP・相関・チェーン、手前のフレーム上限と期限・取消を検証した。正確パスの試験は、Unicodeと大文字小文字を保持し、空成分・相対成分・NUL・パターンを拒否することを確認した。独立点検は指摘0件。

LinuxでNode.js無しのFile接続を2回新規に開き、属性を交渉してローカル終了した。両回とも水準24・CCSID 1200、相手上限1 GiB、ローカルフレーム上限256 KiB、本文チャンク上限32 KiBだった。 `verification/native-file-bootstrap.json`

## T2。単一属性と有界のディレクトリーページ

LinuxとWindowsネイティブで各949件、各63バイナリ。失敗・無視は0件。Linuxの全ターゲットClippyが通過した。

追加した固定対向9件で、旧・新水準のサイズと日時、単一属性とRC2/3、RC18の空完了、63行と64番目の終端、上限での確定ページ、ドット行を公開から除いた再開、再開値の循環、返却不整合、受信前の累積ワイヤ上限、取消を確認した。受理済みの拒否と、接続無効・未解釈の返信による退役も確認した。独立点検は指摘0件。

LinuxのNode.js無し実機で、新規2接続とも事前に両ACS経路で所有を確認したホームの属性、1行ずつの異なる2ページ、存在しない対象とローカル終了が成立した。 `verification/native-file-directory.json`

## T3〜T7。本文、書込、変更とビルド済み検証

T1〜T7を検証して個別にコミットした。各タスクのLinux／Windowsネイティブの件数と範囲は [タスク台帳](tasks.md) にある。T7の両OSではHostserverのRust各976件、Node.js無しPATHのPython契約各28件が通過した。コンパイル済みprobeの固定対向は、1本のFile接続の正常経路、リンクの本文を開かない経路、無効な入力から接続しない経路を確認した。

既存のプロジェクト検証ファイルを対象に、ACSの高位・直接各2回で正の本文と空EOF、CP15の内容CCSID、専用閉鎖を確認した。T3では汎用応答の長さを専用CLOSEにも適用していた。T4で専用8バイト・汎用4バイトの別形式を採用し、閉鎖予算を補正した。隔離したソースで専用応答を旧4バイト解釈に戻した試験は、ハンドル閉鎖の肯定を受け入れず1件失敗した。現行ソースの同じ検査は通過した。 [ACSの本文と閉鎖](verification/acs-ifs-bounded-fixture.json)

同じ製品ソースで、LinuxとWindowsネイティブのコンパイル済みprobeをNode.js無しPATHから各2回実行した。本人のホーム属性、続き付き2ページ、不在の読み取り専用OPEN、専用ファイルの本文とEOF、内容CCSID、明示CCSIDでの変換、ホストのハンドル閉鎖と接続のローカル終了までを確認した。 [両OSの実機結果](verification/native-file-compiled-live.json)

## 正式テスト R1

製品ソースは `8595576`。Cargoは両OSで延べ5,302件が通過し、失敗・無視とも0件。Node.js無しで直接起動したビルド済みバイナリは各OSで63件。実機各2回は同じ製品ソースのT7の証跡を照合した。 [正式試験の集計](verification/formal-test-r1.json)

| 構成 | Linux | Windowsネイティブ |
|---|---:|---:|
| 既定feature・全ターゲット | 546 | 546 |
| EBCDIC・全ターゲット | 33 | 33 |
| client feature・全ターゲット | 976 | 976 |
| 既定feature doctest | 49 | 49 |
| client feature doctest | 71 | 71 |
| ビルド済みのNode.js無し再実行 | 976 | 976 |

両OSでhostserverのexamplesビルドとClippy、同じ製品ソースのNode.js無しPython契約各28件が通過した。Linuxではworkspaceビルド、smokeの事前examplesとfmtを確認した。既存smokeのProgram self-checkとPython契約はIFSの準備と入出力の検査も行う。通常のIFS起動はビルド済みprobeの固定対向と読み取り専用実機で検証した。

### 受け入れ基準ごとの判定

- AC1 pass。固定対向で単一属性、確定ページ、続き・末尾・上限・拒否・不在を確認。両OSの実機で異なる2ページと続き、不在の対象を確認。
- AC2 pass。短い応答、32ビット・64ビットの範囲、EOFと途中失敗、パスと内容CCSID、無効な文字列を固定対向で確認。実機で正の本文とEOF、同一ハンドルの内容CCSIDと変換を確認。
- AC3 pass。固定対向で事前検査、新規作成・更新・明示置換、部分書込、ディレクトリー作成と2種類の削除、既定非置換と明示置換の改名を確認。
- AC4 pass。固定対向で送受信の各上限・別枠の閉鎖、期限・取消、確認済み接頭範囲、再送しない送達不明を検査。実機でハンドル閉鎖とローカル終了を確認。
- AC5 pass。パスと種別、相関、LL/CP、既知拒否と不正終端、本文と識別子の秘匿をwire・client・コンパイル済みprobe・Pythonで確認。
- AC6 pass。ACSの高位・直接各2回、Linux・WindowsネイティブのNode.js無し読み取り専用各2回、両OSのビルド済み成果物と合成変更を確認。

### 失敗の証跡

このラウンドでは失敗が発生していない。実装段階での専用閉鎖応答の修正と隔離した変異試験はT3〜T7の記録を参照。

### 起動確認

```text
smoke: 20261119-native-hostserver-ifs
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
............................
----------------------------------------------------------------------
Ran 28 tests in 1.541s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.040s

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

実機の変更操作とTLSは未確認。作成・更新・削除・改名は固定対向で確認した。HTTPやMCPやGUIの公開と権限の結線は親のアプリ統合に引き継ぐ。

## T8。正式レビューR1の修正

LinuxとWindowsネイティブでHostserver回帰各978件が通過した。失敗・無視はいずれも0件。追加2件で復号開始前と同期復号中の期限、期限後に接続を返さないことを確認した。既存の固定対向は、確定した本文とEOF・ハンドル閉鎖を文字失敗時にも利用できることを確認した。

隔離したコピーで同期変換直後の検査と接続返却の期限検査を外すと、追加した2件が失敗した。現行ソースでは両方通過した。独立点検は指摘0件。

## 正式テスト R2

製品ソースは `fc6a218`。Cargoは両OSで延べ5,310件が通過し、失敗・無視とも0件。Node.js無しで直接起動したビルド済みバイナリは各OSで63件。実機は同じ製品ソースでLinux／Windowsネイティブから各2回を新規に実行した。 [再検証の実機結果](verification/native-file-compiled-live-r2.json) [正式試験の集計](verification/formal-test.json)

| 構成 | Linux | Windowsネイティブ |
|---|---:|---:|
| 既定feature・全ターゲット | 546 | 546 |
| EBCDIC・全ターゲット | 33 | 33 |
| client feature・全ターゲット | 978 | 978 |
| 既定feature doctest | 49 | 49 |
| client feature doctest | 71 | 71 |
| ビルド済みのNode.js無し再実行 | 978 | 978 |

両OSでhostserverのexamplesビルドとClippy、同じ製品ソースのNode.js無しPython契約各28件が通過した。Linuxではworkspaceビルド、smokeの事前examplesとfmtを確認した。既存smokeのProgram self-checkとPython契約はIFSの準備と入出力の検査も行う。通常のIFS起動はビルド済みprobeの固定対向と読み取り専用実機で検証した。

### 受け入れ基準ごとの判定

- AC1 pass。固定対向で単一属性、確定ページ、続き・末尾・上限・拒否・不在を確認。両OSの実機で異なる2ページと続き、不在の対象を確認。
- AC2 pass。短い応答、32ビット・64ビットの範囲、EOFと途中失敗、パスと内容CCSID、無効な文字列を固定対向で確認。実機で正の本文とEOF、同一ハンドルの内容CCSIDと変換を確認。
- AC3 pass。固定対向で事前検査、新規作成・更新・明示置換、部分書込、ディレクトリー作成と2種類の削除、既定非置換と明示置換の改名を確認。
- AC4 pass。固定対向で送受信の各上限・別枠の閉鎖、期限・取消、確認済み接頭範囲、再送しない送達不明を検査。実機でハンドル閉鎖とローカル終了を確認。
- AC5 pass。パスと種別、相関、LL/CP、既知拒否と不正終端、本文と識別子の秘匿をwire・client・コンパイル済みprobe・Pythonで確認。
- AC6 pass。ACSの高位・直接各2回、Linux・WindowsネイティブのNode.js無し読み取り専用各2回、両OSのビルド済み成果物と合成変更を確認。

### 失敗の証跡

このラウンドでは失敗が発生していない。期限検査についての隔離した退行注入はT8を参照。

### 起動確認

```text
smoke: 20261119-native-hostserver-ifs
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
............................
----------------------------------------------------------------------
Ran 28 tests in 1.644s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.043s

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

実機の変更操作とTLSは未確認。作成・更新・削除・改名は固定対向で確認した。HTTPやMCPやGUIの公開と権限の結線は親のアプリ統合に引き継ぐ。
