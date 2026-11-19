# 検証記録 — IBM i データ待ち行列

## T1。明示した対象名とサービスの初期交換

LinuxとWindowsネイティブでHostserver回帰各984件、各63バイナリ、失敗・無視0件。追加6件は正確な対象名と秘匿、属性交換の型付きメタデータ、対象サービスや相関の誤り、テンプレート／レベル／RC／リリースの不正、物理上限、期限と取消、およびローカルの接続終了を確認した。Linuxの全ターゲットClippyと既定featureのチェックが通過し、独立点検は指摘0件。

LinuxのNode.js無しPATHでData Queueの新規実機接続を2回検証した。両回ともサービス交換、レベル0とローカル64 KiB上限、ローカル終了を確認した。 [実機証跡](verification/native-dtaq-bootstrap.json)

## T2。属性と共通応答

固定対向で属性要求の対象順序と埋め、FIFO・LIFO・キー長、最大長、送信者保存・強制保存、説明の秘匿を照合した。認識済みの不在と権限拒否の後に同じ接続で属性を取得できること、誤相関・不正属性・不正診断・未確認RCで接続が閉じること、送信前のローカル上限拒否で接続を維持することを確認した。

LinuxのNode.js無しPATHで認証から新規に2回接続した。各回、一時ライブラリー内の不在対象への属性要求を同じ接続で2回行い、相関済みの不在拒否、接続維持、ローカル終了を確認した。正の属性応答を新規実機では未確認。 [実機証跡](verification/native-dtaq-attributes.json)

LinuxとWindowsネイティブのHostserver回帰は各991件、各63バイナリ、失敗・無視0件、追加7件。Linuxの既定featureと全ターゲットClippyが通過し、独立点検は指摘0件。

## T3。非消費の参照と消費

固定対向で即時、正の秒、ホスト無期限の待機値を確認した。peekとreceiveの区別、全6検索条件、キー生バイト、本文とキーの上限、送信者欄と秘匿、空応答と本文CP付き0バイト、本文やキーの異常、要求モードとCPFの対応、期限と取消後の再送抑止を確認した。

LinuxのNode.js無しPATHで新規認証済み接続を2回確保し、不在属性に続けて同一接続で待機0の不在peekを確認してローカル終了した。この観測に先立つ1回は認証済み接続の確立段階で失敗し、データ待ち行列操作を送らなかった。後続の2回は独立に接続を確立した。正のエントリーと消費は新規実機で未確認。 [実機証跡](verification/native-dtaq-peek.json)

LinuxとWindowsネイティブのHostserver回帰は各997件、各63バイナリ、失敗・無視0件、追加6件。Linuxの既定featureと全ターゲットClippyが通過し、独立点検は指摘0件。

## T4。送信・作成・消去・削除

固定対向で各操作のテンプレート、送信時の応答要求と本文→キーのCP順、作成の全権限と既定権限、順序、説明、保存設定、消去対象の明示を確認した。上限を超える本文、キー、説明と変換不可能な説明は送らない。既存対象の作成拒否後は置換要求を送らない。完全な相関済み肯定と、矛盾した診断、別相関、別操作の肯定、通信断および期限切れを区別し、確認できなかった接続を退役させた。送信と変更の新規実機は未確認。

LinuxとWindowsネイティブのHostserver回帰は各1003件、各63バイナリ、失敗・無視0件、追加6件。Linuxの既定featureと全ターゲットClippyが通過し、独立点検は指摘0件。

## T5。公開検証入口

Node.js無しで、ビルド済みRustシナリオをLinuxとWindowsネイティブから新規各2回実行した。全4回で交渉、不在属性、同じ接続の待機0・非消費peekの不在応答、ローカル終了を確認した。 [実機証跡](verification/native-dtaq-compiled-live.json)

コンパイル済み固定対向で、正の属性や権限拒否からpeekへ進まず、空応答を不在扱いしないこと、名前・CCSID・スコープ外欄の異常で接続を始めないことを確認した。Python契約は両OS各31件で、追加3件が明示設定、閉じたレシート、失敗後の反復停止を確認した。

LinuxとWindowsネイティブのHostserver回帰は各1005件、各63バイナリ、失敗・無視0件、追加2件。Linuxの全ターゲットClippyが通過し、独立点検は指摘0件。

## 正式テスト R1

製品ソースは `4885238`。Cargoは両OSで延べ5,420件が通過し、失敗・無視とも0件。Node.js無しで直接実行したビルド済みバイナリは各63件。実機確認は同じ製品ソースをLinux／Windowsネイティブから各2回、新規起動した。 [実機結果](verification/native-dtaq-compiled-live.json) [正式試験の集計](verification/formal-test.json)

| 構成 | Linux | Windowsネイティブ |
|---|---:|---:|
| 既定feature・全ターゲット | 547 | 547 |
| EBCDIC・全ターゲット | 33 | 33 |
| client feature・全ターゲット | 1,005 | 1,005 |
| 既定feature doctest | 49 | 49 |
| client feature doctest | 71 | 71 |
| ビルド済みのNode.js無し再実行 | 1,005 | 1,005 |

両OSでhostserverのexamplesビルドとClippy、Node.js無しのPython契約各31件を通過した。Linuxではworkspaceビルド、smoke対象のexamplesとfmtを確認した。既存smokeのProgram self-checkに新しいData Queueシナリオの入力準備を含め、同じsmokeでPython契約を起動する。ビルド済みprobeの通常入口は固定対向と読み取り専用実機で確認した。

### 受け入れ基準ごとの判定

- AC1 pass。認証後の交渉、完全修飾名、順序、最大長、キー長、送信者と保存設定、説明の秘匿を固定対向で確認した。実機は交渉と不在属性を確認した。
- AC2 pass。固定対向でpeekと消費、六つの検索条件、待機・空・本文・キー・送信者、未確認応答を区別した。実機は不在属性の後、同じ接続で待機0の非消費peekを確認した。
- AC3 pass。各変更のテンプレート、未送信、肯定、拒否、効果不明、既存対象の非置換を固定対向で確認した。
- AC4 pass。固定対向の上限、絶対期限、取消、ソケット退役と自動再送なしを検査した。実機は既知拒否後の再利用とローカル終了を確認した。
- AC5 pass。要求種別と対象、相関、長さ・LL/CP、診断の位置、肯定と拒否の認定、秘匿をwire・client・コンパイル済みprobe・Pythonで検査した。
- AC6 pass。ACSの高位と直接を各2回、Linux・WindowsネイティブのNode.js無し起動を新規各2回、両OSで通常試験、ビルド済みNode.js無し試験と固定対向の変更を検証した。

### 失敗の証跡

この正式ラウンドでは失敗が発生していない。

### 起動確認

```text
smoke: 20261119-native-hostserver-data-queue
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
...............................
----------------------------------------------------------------------
Ran 31 tests in 1.996s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.071s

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

専用行列の条件が揃っていないため、新規実機の正の属性やエントリー、空応答、正のキー付き、消費、送信・新規作成・消去・削除は未確認。固定対向で検証した。TLSは新規実機で未確認。HTTP・MCP・GUIへの結線と権限は親の統合作業で扱う。
