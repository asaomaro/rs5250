# テスト結果 — Databaseの検証資産

## T1. 専用検証コマンドの入力と起動前検査

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各873件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト63本、873件を直接実行しました。client examples、Clippy、fmt checkが成功しました。コンパイル済みSQL検証コマンドの `--self-check` と閉じた入力の拒否も両OSで確認しました。

シナリオ、バージョン、必須フィールド、認証コンテナ、入力上限1,048,576バイト、SQL操作のタイムアウトを接続の準備前に検査します。入力上限のちょうど内側に収まる有効な入力と、その1バイト超過を確認しました。重複キー、バージョン、タイムアウト、nullの認証要素と入力上限の5変異を実行時失敗で捕捉し、完全復元しました。独立点検は指摘0件です。証跡は `verification/t1-linux.json`、`verification/t1-windows.json`、`verification/t1-mutations.json` です。

このタスクでread_onlyの接続は認証とSQL属性の初期化段階でローカル終了し、scenario_unavailableを返します。SQLの実行はT2以降、実ホストの検証は親の統合で行います。


## T2. 固定のread-only SQLと型付き結果

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各873件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト63本、873件を直接実行しました。client examples、Clippy、fmt checkも成功しました。

両OSのコンパイル済み検証コマンドを、同じOSの閉じた合成TCP peerで実行しました。準備済みの整数markerに符号付き32bitの下限と別の値を渡して一つの文を再利用し、終端と同じフレームに入った1行を確認しました。別の固定queryでNULL、負の小数の精度とscale、文字を検査しました。全3操作の確認と終了を受信し、値が不一致のケースでは先に確定した2操作を保持して、その時点で接続を閉じました。

末尾行の破棄、型検査の省略、marker値の変更、解放前の再利用という4変異を合成peerが検出し、ソースを完全復元しました。独立点検は指摘0件です。証跡は `verification/t2-linux.json`、`verification/t2-windows.json`、`verification/t2-mutations.json` です。実ホスト上でのこのコマンドの実行は親の統合に残ります。


## T3. BLOBとSBCS CLOBの固定検証

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各874件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト63本、874件を直接実行しました。client examples、Clippy、fmt checkも成功しました。両OSでコンパイル済みコマンドを使ったread-only二件とLOB二件のループバックが通りました。

明示したLOBしきい値1を初期属性要求に載せ、出力BLOBとCLOBを型で照合しました。BLOBの分割バイトとCLOBの逐次テキストを比較しました。入力locatorでは初回書き込み、途中上書き、切り詰め後のバイトと長さ、SQLへのbind、解放後の失効を検査しました。出力バイトが不一致のケースは後続要求を送らず閉じました。しきい値、上書き位置、切り詰め長、内容比較、解放の5変異で試験が失敗し、ソースを完全復元しました。

独立点検は指摘0件です。証跡は `verification/t3-linux.json`、`verification/t3-windows.json`、`verification/t3-mutations.json` です。しきい値を指定したnativeの実ホスト動作は親の統合に残ります。


## T4. 専有一時表と独立した取消

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各875件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト63本、875件を直接実行しました。client examples、Clippy、fmt checkも成功しました。コンパイル済みSQLコマンドの合成TCP peer検証は両OSで各10件です。

作成応答を確認した同一会話でのみ、固定のQTEMP一時表に書き込み、コミット、ロールバック、自動コミットへの設定変更と削除を実行しました。元のSourceで行が保持されたF21の条件を固定し、rollbackでlogged表が復元する保証には広げていません。作成応答を失った例では、他の要求を出さずremote_unknownを返しました。主または後続に矛盾するSQLCAがある場合、既知の削除応答は保持し、表の不在は未確認としました。

取消は別途認証した同じクライアントのDatabase接続で、初回に確認した対象jobに送ります。制御受理・拒否、元のSQLの完了、終了時のDeliveryを個別に確認しました。対象と制御の認証要素は個別に受理します。実ホストの処理中断は未確認です。

独立点検の初回指摘1件を修正し、再点検は指摘0件でした。未確認の作成、境界の識別、診断の不一致と矛盾、取消拒否のDelivery、元SQL結果の7変異で実行時失敗を確認し、ソースは完全復元しました。証跡は `verification/t4-linux.json`、`verification/t4-windows.json`、`verification/t4-mutations.json` です。


## T5. 同じOSで管理する検証ハーネス

LinuxとWindowsネイティブでNode.jsをPATHから外し、既存Programハーネス21件、SQLハーネス8件、コンパイル済みRust例を起動する合成TCP peer 10件を各OSで確認しました。RustのバイナリはT4のものを使いました。SQLの各シナリオを同じ実行経路に通し、不明な応答や期限切れの後には新しい試行を始めないことも確認しました。

実行形式の確認、取消専用の認証入力、後続試行の停止、可変バッファの消去、標準エラーに現れた秘密の5変異を実行時に検出し、ソースを完全復元しました。独立点検は指摘0件です。証跡は `verification/t5-linux.json`、`verification/t5-windows.json`、`verification/t5-mutations.json` です。実ホストは親の統合で検証します。


## T6. 失敗語彙、出力境界と確認済み操作

Rustの失敗コード・phase・delivery・シナリオ・入出力上限をハーネスと照合しました。LinuxとWindowsネイティブで、Node.jsの無いPATHからProgramハーネス21件、SQLハーネス11件と合成TCP peer 12件が各OSで通過しました。RustのバイナリはT4のものを使用しました。合成peerが一時表の作成または削除を肯定した後の解放応答を送らない2ケースを追加し、先に確認した状態と未完了の操作数を別々に返すことを確認しました。

重複JSONキー、上限とその1バイト超過、負数と真偽値の操作数、終了コードとの不一致、秘密が混入した不正UTF-8の発行拒否を確認しました。正当な作成確認を捨てる変更、操作数と状態の照合省略、重複キーの許容、終了照合の省略、容量上限の変更を検出し、該当ソースを完全復元しました。独立点検1件は修正後に再点検し、指摘0件です。証跡は `verification/t6-linux.json`、`verification/t6-windows.json`、`verification/t6-mutations.json` です。


## T7. 公開手順と起動検証

Linuxでは固定オフライン依存でworkspace、SCS examples、hostserver client examplesを事前ビルドし、専用Xvfbでaidev smokeの8コマンドが通過しました。WindowsはネイティブMSVCでclient examplesを事前ビルドし、Node.jsをPATHから外した状態でSQL self-check、Programの21件、SQLハーネスの11件、合成TCPの12件を確認しました。独立点検の指摘に従ってトランザクション前の資源解放を文書に記載し、再点検は指摘0件でした。

Pythonは通常検証と実ホスト検証のツールです。子の確認には実ホストを使いませんでした。結果は `verification/t7-linux.json`、`verification/t7-windows.json` に記録しました。


## 子06の正式テスト

| 構成 | Linux 合格 / テストバイナリー数 | Windows MSVC 合格 / テストバイナリー数 |
|---|---:|---:|
| workspace default / all-targets | 988 / 106 | 987 / 106 |
| workspace client / all-targets | 1319 / 109 | 1318 / 109 |
| hostserver defaultドキュメント | 49 / 1 | 49 / 1 |
| コンパイル済みhostserver client・Node.js無し | 875 / 63 | 875 / 63 |

オフライン固定依存のworkspace build、SCSとhostserver clientのexamples、workspace client Clippy、fmt checkが成功しました。全構成の失敗とignoredは0件です。OS間でdefault/clientのテスト名と出現回数を照合しました。既存のUnix限定シンボリックリンク検証はLinuxで1件実行しました。工程の合格件数6362は、両OSのdefault、client、Node.js無し再実行の合計です。同じ試験を構成ごとに数えています。

証跡は `verification/formal-linux.json`、`verification/formal-windows.json`、`verification/formal-platform-difference.json` です。

## 受け入れ基準ごとの判定

| 基準 | 子06の確認範囲 |
|---|---|
| AC1 | 入口の明示設定・同OS所有・開始前の拒否を確認。実ホスト認証は親の統合へ引き継ぎ |
| AC2 | 固定marker再利用、フェッチ終端、終了と既知の段階を両OSの合成peerで確認 |
| AC3 | NULL・符号付き整数・負の小数・文字の固定値を実行して比較し、安全な分類と件数だけを公開 |
| AC4 | しきい値を使ったBLOB・SBCS CLOB、入力の上書き、切り詰め、解放を合成peerで確認 |
| AC5 | 専有一時表、部分応答の保持、取消の制御応答と元SQLの完了の分離を合成peerで確認 |
| AC6 | 絶対期限、入出力上限、同OS子の終了、閉じた結果、失敗時停止とNode.js無しの動作を確認 |
| AC7 | 両OSのworkspace試験、Linux smoke、Windowsの固定probe、公開検証手順を確認。実機比較は親工程 |

## 失敗の証跡

この正式ラウンドは失敗0件です。

## 起動確認（smoke）

公開した8コマンドを専用Linux Xvfbで実行しました。

```text
smoke: 20261117-native-hostserver-database/06-verification-assets
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-hostserver-database に刻みます
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/pcml_native
{"prepared":true,"arguments":2,"frame_bytes":71,"network":false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 6, "cancel_cases": 2, "passed": 12, "nodefree_child": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 8 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.627s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.058s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

## 未確認範囲

native実ホストのrollbackによるlogged表の復元と取消による処理中断・副作用は未確認です。実機対照は権限と所有が確認できる固定シナリオへ限定します。Windows GUIのSCSフォーカス、macOS、IME、OS clipboard、実印刷も未確認です。これらはテスト実行時のignored件数に含めていません。

## T8. mode2の一時表観測と未分類応答の停止

LinuxとWindowsネイティブでNode.js無しのコンパイル済みプローブを合成対向に当て、両OS各15ケースに成功しました。一時表は9ケースで、1行と2行、0行の拒否、返信なしや未分類応答で後続SQLを送らず閉鎖、作成と削除ack後の解放失敗、合わない診断を確認しました。受け取った未分類応答でPythonが次の試行を行わないことも両OSの11件のハーネス試験で確認しました。

Linuxでrollback後2行固定へ一時的に戻すと1行を返す対向の試験が失敗しました。修正を復元し、コンパイルし直して15ケースを再確認しました。初回のビルドで共有の行確認コールバックの型を適用する関数を取り違え、ケースで露呈して訂正しました。RustとPythonに同じ型と件数制約を適用し、前段階の値、真偽値、文字列と範囲外の件数を拒否しました。

公開する件数は固定した合成行の観測値です。PUB400で状態不明となった初回の作成は再実行していません。証跡は `verification/t8-transaction.json` です。

## 子06の正式テスト R2

| 構成 | Linux | WindowsネイティブMSVC |
|---|---:|---:|
| hostserver既定feature・全ターゲット | 544 | 544 |
| hostserver client feature・全ターゲット | 873 | 873 |
| コンパイル済み63本をNode.js無しで再実行 | 873 | 873 |
| doctest | 49 | 49 |

合格延べ4,580件は既定・clientとNode.js無し再実行を合算した結果です。失敗とignoredは0件で、両OSの必要examples、ClippyとLinuxのfmtも通過しました。Linuxの専用Xvfbで起動確認12コマンドが通過し、更新後の一時表を含む合成対向も成功しました。証拠は `verification/formal-t8.json` です。

- AC5。未分類の実行応答を受けた対向で後続SQL無しとソケット閉鎖、8回指定のハーネスが初回で停止すること、作成・削除ackと解放の結果を確認しました。
- AC6。観測済みの行数だけを許し、真偽値・文字列・範囲外・未到達の値を拒否しました。出力は固定の二つの候補値と閉じた状態です。
- AC7。両OSのコンパイル済みプローブ、スモーク、公開手順を同期しました。実機の一時表の作成状態は親D27・D28に残ります。

### 失敗の証跡

正式R2の対象試験はすべて通過しました。T8の初回適用と変異の失敗はT8節に記録しました。

### 起動確認 R2

```text
smoke: 20261117-native-hostserver-database/06-verification-assets
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-hostserver-database に刻みます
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
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.545s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.049s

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
