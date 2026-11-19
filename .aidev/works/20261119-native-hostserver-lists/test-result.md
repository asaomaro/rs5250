# 検証記録

## T1。オブジェクト一覧と共通会話

LinuxとWindowsネイティブで `cargo test -p ts5250-hostserver --features client --all-targets --offline --locked` が各884件通過した。各63バイナリで失敗・無視0件。今回の合成TCPは各11件で、空、複数ページ、累積上限、閉鎖拒否、途中切断とfuture破棄を含む。対向はヘッダーの相関、Program引数およびQGYの4バイトハンドルも照合した。

タスク点検の修正について、失敗に添えるProgram返信だけを破棄する形へ一時的に戻すと、受付外の開設状態と32回目の構築中状態を検査する2件がともに失敗した。実装を戻し、両OSの本試験と同じ返信保持を確認した。

## T2。ユーザー一覧

LinuxとWindowsネイティブで同じhostserver回帰試験が各887件通過した。各63バイナリで失敗・無視0件。追加した3件では、全5条件とグループ引数、グループ0・16・超過、CCSID 939の説明と不正シフト、不正行を含むページの非公開および同一ソケットの閉鎖を確認した。LinuxのClippy全ターゲットは警告0件。独立点検は指摘0件。

## T3。ジョブ一覧

LinuxとWindowsネイティブのhostserver回帰試験が各893件通過した。各63バイナリで失敗・無視0件。追加6件は108バイトの選択、60バイトの行、4バイトの定義とキー数、同じソケットのQUSRJOBIと完全修飾名、0件・複数件で明細を要求せず閉鎖すること、別ジョブの行を採用しないこと、利用不能な行、開設前の通信切断を含む。Linuxの全ターゲットClippyと独立点検は指摘0件。

## T4。検証用の実行入口と実機

LinuxとWindowsネイティブでhostserver回帰試験が各895件通過し、失敗・無視0件。各63バイナリで、コンパイル済みprobeの新規合成対向2件を含む。両OSでNode.js無しPATHのself-checkおよび既存のPythonハーネスの契約23件が通過した。Python側の23件には今回の固定スキーマの受理・拒否、失敗以後の反復中止を含む。独立点検は指摘0件。

安全実機は両OSで新規ワーカー各2回。標準オブジェクト1件、ページサイズ1で異なる2件、自分のプロファイル1件、同じ会話で同定したジョブ1件、空一覧0件を確認した。各回5件のQGY閉鎖応答と、その後の会話の再利用、最後のローカル終了が成立した。証跡は `verification/native-linux-lists.json` と `verification/native-windows-lists.json`。ACSの2経路各2回は `verification/acs-source-lists.json` を参照。

既存Program probeのself-checkが一覧の入力準備も実行し、登録済みPython契約も一覧を検査するため、smokeコマンドは同じ入口を使用する。compiled probeの合成対向と許可された実機は通常回帰・個別実機条件で確認する。

## 正式テスト R1

検査した製品ソースは `76e3308`。タスク中に同じソースで採った実機の証跡と照合し、正式テストで既定・任意feature、公開入口のコンパイル済み再実行、起動を確認した。`verification/formal-test.json` に件数を記録した。

| 構成 | Linux | Windowsネイティブ |
|---|---:|---:|
| hostserver既定feature・全ターゲット | 544 | 544 |
| hostserver client feature・全ターゲット | 895 | 895 |
| Node.js無しでコンパイル済み63本を直接実行 | 895 | 895 |
| doctest | 49 | 49 |

Cargoの延べ4,766件が通過し、失敗・無視0件。両OSでhostserverの事前examples buildとClippy、Linuxでworkspaceと起動用examplesのビルド、fmtが通過した。Python契約は各23、WindowsネイティブのprobeはNode.js無しPATHでself-checkを通過した。

### 受け入れ基準ごとの判定

- AC1 pass。ACS原典と2経路2反復の観測、3つのNative公開入口と固定レコードを照合。
- AC2 pass。両OSの実機で空・単一・複数ページ、両OSの合成で不正な長さ・状態・文字、ページ単位の確定を確認。
- AC3 pass。件数上限、レコード幅・位置、単発および累積予算、32回の構築中上限、進展しない返信を確認。
- AC4 pass。相関と同会話、開設前・送達不明と既知ハンドル、拒否と閉鎖応答、取消時の破棄を確認。
- AC5 pass。両OSのネイティブ・Node.js無しの実行、実機各2回、Linuxの起動を確認。スプールは同じCommand内の一覧取得・閉鎖を利用できる。固有の取得実装はスプール作業が担当。

### 失敗の証跡

このラウンドで失敗は発生していない。T1の診断保持の変異で意図して失敗を確認した記録はT1節に保持する。

### 起動確認

```text
smoke: 20261119-native-hostserver-lists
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
.......................
----------------------------------------------------------------------
Ran 23 tests in 1.693s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.058s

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

実機の接続はユーザー指定の平文経路。実機TLS、実機の非空グループ配列、実機の構築中・異常応答と通信断、macOS実機は未確認。非空グループと異常経路は合成対向を使用した。QGYの閉鎖応答とプロセス終了を、ホストジョブ自体の終了確認には数えていない。
