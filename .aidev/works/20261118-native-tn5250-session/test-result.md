# テスト結果 — TN5250表示セッションとネットワーク接続

## T1. 能力返信とセンス

LinuxおよびWindowsネイティブMSVCで、TN5250 examplesをビルド後に全ターゲット27バイナリーの372件ずつを実行し、両OSで失敗・ignoredは0件でした。Clippyは両OS、fmtはLinuxで通過です。

モデル2/5、CCSID37/939、Unicode有無の合成入力で、Telnet終端を含むACSの正返信24件と一致しました（research F8）。D9/72の負応答は14バイトのGDSで、同一レコードの先行返信を保持し、後続命令を打ち切りました。次レコードは処理できます（F9）。既存26ケースの制御・応答判定と、reply容量不足の拒否も通過しました。確立した実ホストとの返信の送受信は後続です。

EORを宣言長に加えない、sense後も処理する、最大返信サイズを検査しない変異をLinuxの対象試験が3件とも検出し、元のソースと合格を確認しました。`verification/t1-mutations.json` を参照してください。

## T2. Telnetモード遷移とAIDの対応

LinuxおよびWindowsネイティブMSVCのTN5250全ターゲットで377件（各27バイナリー）が通過し、失敗・ignoredは0件です。各OSのexamplesビルドとClippy、Linuxのfmtも通過しました。

同一受信batchのGDSがモード撤回通知より先に届く条件を、EOR有無の両方で確認しました。通知がイベント上限を超えた場合はbatchを破棄して終端します。READ待機のAIDと即時送信、無関係な返信、実際のREADによる解放、CLEARと同じ生AIDを含むホスト復元を区別しました。合成テストで、モード遷移通知を外す、復元へ操作IDを引き継ぐ、READと送信effectの対応を失う変異を検出し、元のソースと合格を確認しました。`verification/t2-mutations.json` を参照してください。

## T3. DNSと直接TCP/TLS

Linuxの初回3クレート回帰は1,270件が合格しました。静的検査はDNS設定を格納した `Endpoint` のサイズ差で停止したため、クローン可能な準備済みDNS設定を共有参照へ変え、最終構成を再検証しました。

```text
error: large size difference between variants
  --> crates/tn5250/src/session/transport.rs:181:1
```

共有参照を使う最終構成で、LinuxとWindowsネイティブMSVCの3クレート、両client feature、全94バイナリーの1,270件ずつが通過しました。失敗・ignoredは0件。examplesビルド、両OSのClippyとLinuxのfmtも通過です。両OSで通常構成のコンパイルを確認し、Linuxで通常構成からI/O依存を要求しないことを `cargo tree` で確認しました。

合成UDP/TCP DNSは取消・期限・タスクと実ソケットの回収、表示側の合成TLSは信頼鎖と接続名、TCP半閉鎖、接続候補の境界を試験しました。TCP/TLSで成功する送信の後始末と、試験用の容量が限られたストリームでの部分送信・取消を確認しました。証明書の照合名を書き換える、期限後の成功を通す変異を検出し、実装を戻して成功を確認しました。`verification/t3-native.json` と `verification/t3-mutations.json` を参照してください。

## T4. 開始確認、NVT、認証providerと表示

LinuxとWindowsネイティブMSVCのclient全ターゲットで各391件（各27バイナリー）が通過しました。各OSでexamplesビルドとClippy、Linuxでfmtも通過。新規合成loopback 7ケースでNVTの参照専用表示、実測の開始確認、通常画面、固定名拒否と同一ソケットでの名前再候補、seed付きとseedなし、認証の途中取消を確認しました。

T4 R1が指摘した能力返信の上限を合成loopbackで切り分けました。修正前は上限13で表示を受理してテストが終了101。修正後は送信APIの前にGDS長を照合し、接続を閉じ、画面を発行せず、合成peerは交渉返信の後にEOFを観測しました。R2の点検指摘は0です。

原典の実ホスト2接続で観測したmisc1・変動ヘッダーの数値は `verification/source-live-startup.json`。こちらは匿名ACSの計測で、Rustの実機接続試験はT7です。

## T5. 入力の世代、保留と送信結果

LinuxとWindowsネイティブMSVCのclient全ターゲットはそれぞれ397件・27バイナリーが合格し、失敗・ignoredは0件でした。初回Clippyのlet条件のネストを解消して再検証しました。

別の接続・過去の画面の入力拒否、READ待ちAIDの実送信・peer EOF・期限前の未送信、途中送信の取消時の不明、メッセージとSysReqの保留・順序、部分GDSとTelnet交渉中のEOFを検証しました。保留容量は件数とバイト数を独立に試し、バイト数ちょうどの成功と1バイト超過でのEOF・画面の失効を確認しました。

試験が、保留バイト上限を外す、別の画面の操作を受理する、途中writeの所有を未送信扱いする変異の3件を検出。元のソースに戻して対象が成功しました。`verification/t5-mutations.json` を参照してください。

## T6. アプリが使うRustセッション入口

LinuxとWindowsネイティブMSVCのclient全ターゲットはそれぞれ404件・28バイナリーが合格し、失敗・ignoredは0件です。各OSのexamplesとClippy、Linuxでfmtも通過しました。

通常の公開入口から、受信を休止した購読者へ履歴を溜めないこと、待つ操作は一枠、過去トークンは拒否、終了と接続失敗の際は現在画面を失効、参照が残ってもハンドル・runtimeの破棄で停止することを確認しました。受信境界でのアイドルを保ち、途中フレームは個別の期限で閉じます。

R1で見つかった部分受信期限の逸脱は、容量の小さい合成I/Oに入力を1部分だけ書くテストで修正前終了101、修正後通過でした。読取と操作で同じ最短期限を使い、タイムアウトの結果を操作側へ返すより先に終端状態を公開します。

## T7. 両OSの実ホストと標準の欄操作

両OSのTN5250 client全ターゲットで各404件と、サーバーcrateに置いた検証exampleの単体試験各3件が通過しました。失敗・ignoredは0件。両OSのClippyとLinuxのfmt、Node無しPATHでの固定 self-check、LinuxでPython harnessの4件も通過しました。

指定実機に平文で接続し、匿名のサインオン欄の表示とローカル停止を各OSで2回確認しました。接続ごとのチャレンジとレベル3の代替パスワードを使い、両OSから各2回、メインメニュー、コマンド欄への標準入力、Enterによる `SIGNOFF`、サインオン画面への復帰、ローカル停止を確認しました。Windowsで1回、二度目の接続が事前のtransport段階で失敗しました。代替パスワードの計算は始まっていません。別の起動で成功を追加確認しました。

Linuxの初回匿名試験はタイトル判定により入力欄を拾えず、画面の物理行・ラベル・欄長・秘匿属性で受理するよう改めました。初回手動サインオンでEnterはflushしましたが、メインメニューは未確認です。初期の固定分類 `signon_rejected` は同形画面だけで早期判定したため、ホスト側の拒否理由は示しません。拒否表示のない同形画面を待ち続けることを合成試験で確認しました。手動入力によるサインオン成功および実機TLSは未確認です。`verification/t7-native-live.json` とD8を参照してください。

## 正式検証 R1の差し戻し

独立点検で再現可能な経路を2件指摘され、回帰の完了判定より先に修正へ戻します。

```text
must: READ待機AIDのEOF・取消でPendingAidが破棄され、Closed公開より前に結果が届く。
must: 未完了SB内のBINARY交渉がRecordModeを発行し、未完了のまま部分受信期限が更新される。
```

R1の2件はLinuxの合成テストで修正前に両方失敗し、修正後は会話テスト16件が通過しました。待機AIDのテストではREADに対応する書き込みが完了した後、同じ受信分の次の書き込みを合成通信路で止めます。公開結果が待つことを確認してから対向を閉じ、終了状態の公開後に `Flushed` が届くことを確認しました。部分受信のテストは交渉を2回挟んでも以前の期限を保ち、SEで終わって同じ受信分から次のSBが始まった際に期限を更新することを確認しました。

最終修正でLinuxとWindowsネイティブの単体227件と公開セッション7件がそれぞれ合格しました。READ待機中のruntime停止で終端と確定した未送信結果を取得できます。LinuxのClippyとfmtも通過しました。

## 正式テスト R2

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1048 | 1046 |
| workspaceの両client featureと全ターゲット | 1377 | 1375 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 440 | 438 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・client・Node.js無し再実行の延べ5724件です。失敗とignoredは0件です。両OSのworkspaceと必要examples、Clippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで実行した `aidev smoke` は10コマンドが成功しました。R2のバイナリーで、同じ実機のメインメニュー、コマンド欄からのサインオフ、画面への復帰と処理停止を両OSから追加で各1回確認しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。稼働ownerからの開始と表示、合成ACS照会24件、複合sense順、装置再候補、NVTと通常表示 |
| AC2 | pass。TCP、信頼済み・誤名・未信頼TLS、拒否と部分EOF、期限、取消、正常停止と実機のサインオフ確認 |
| AC3 | pass。旧トークンの拒否、保留とREADの因果、公開結果の順序、実機のコマンド欄操作 |
| AC4 | pass。作業上限、途中送信の不明、部分受信の期限、失敗後の停止、秘匿、認証スコープ、購読者の非蓄積 |
| AC5 | pass。表のLinux・Windows、Node無し再実行、平文実機、純粋ライブラリーとアプリの公開入口 |

実機TLS、画面入力によるサインオンの成功、macOS実機は未確認です。Tauriの実端末、プリンター、公開トレース、永続資格情報とHTTP/MCPの結線は親の後続範囲です。

### 起動確認

```text
smoke: 20261118-native-tn5250-session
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
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 10 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 2.259s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.203s

OK
....
----------------------------------------------------------------------
Ran 4 tests in 0.004s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

公開セッションを使う手順は `docs/reference/native-tn5250-session.md` にあります。`verification/formal-([{'stage': 'workspace-build', 'exit': 0}, {'stage': 'scs-examples', 'exit': 0}, {'stage': 'hostserver-examples', 'exit': 0}, {'stage': 'display-examples', 'exit': 0}, {'stage': 'default', 'exit': 0, 'binaries': 109, 'passed': 1048, 'failed': 0, 'ignored': 0}, {'stage': 'client', 'exit': 0, 'binaries': 112, 'passed': 1377, 'failed': 0, 'ignored': 0}, {'stage': 'clippy', 'exit': 0}, {'stage': 'doc', 'exit': 0, 'binaries': 1, 'passed': 49, 'failed': 0, 'ignored': 0}, {'stage': 'fmt', 'exit': 0}, {'stage': 'compiled_nodefree_replay', 'binaries': 33, 'passed': 440, 'failed': 0, 'ignored': 0, 'node_tools_unavailable': True}], [{'stage': 'build', 'exit': 0, 'stderr_empty': True, 'receipt': {'stage': 'build', 'exit': 0}, 'ok': True}, {'stage': 'scs-examples', 'exit': 0, 'stderr_empty': True, 'receipt': {'stage': 'scs-examples', 'exit': 0}, 'ok': True}, {'stage': 'hostserver-examples', 'exit': 0, 'stderr_empty': True, 'receipt': {'stage': 'hostserver-examples', 'exit': 0}, 'ok': True}, {'stage': 'display-examples', 'exit': 0, 'stderr_empty': True, 'receipt': {'stage': 'display-examples', 'exit': 0}, 'ok': True}, {'stage': 'default', 'exit': 0, 'stderr_empty': True, 'receipt': {'stage': 'default', 'exit': 0, 'binaries': 109, 'passed': 1046, 'failed': 0, 'ignored': 0}, 'ok': True}, {'stage': 'client', 'exit': 0, 'stderr_empty': True, 'receipt': {'stage': 'client', 'exit': 0, 'binaries': 112, 'passed': 1375, 'failed': 0, 'ignored': 0}, 'ok': True}, {'stage': 'clippy', 'exit': 0, 'stderr_empty': True, 'receipt': {'stage': 'clippy', 'exit': 0}, 'ok': True}, {'stage': 'doc', 'exit': 0, 'stderr_empty': True, 'receipt': {'stage': 'doc', 'exit': 0, 'binaries': 1, 'passed': 49, 'failed': 0, 'ignored': 0}, 'ok': True}, {'stage': 'nodefree', 'exit': 0, 'stderr_empty': True, 'receipt': {'stage': 'nodefree_replay', 'binaries': 33, 'exit': 0, 'node_tools_unavailable': True, 'passed': 438, 'failed': 0, 'ignored': 0}, 'ok': True}], {'linux': {'version': 1, 'kind': 'native_display_verification', 'scenario': 'seeded_signon', 'platform': 'linux', 'requested_runs': 1, 'completed_runs': 1, 'ok': True, 'runs': [{'ok': True, 'status': 'verified', 'exit_code': 0, 'child_stopped': True, 'outcome': 'reported', 'receipt': {'error': None, 'evidence': {'authenticated_menu': True, 'connected': True, 'credentials_submitted': False, 'local_stopped': True, 'proof_prepared': True, 'signoff_confirmed': True, 'signoff_submitted': True, 'signon_form': True}, 'ok': True, 'scenario': 'seeded_signon', 'version': 1}}]}, 'windows': {'version': 1, 'kind': 'native_display_verification', 'scenario': 'seeded_signon', 'platform': 'windows', 'requested_runs': 1, 'completed_runs': 1, 'ok': True, 'runs': [{'ok': True, 'status': 'verified', 'exit_code': 0, 'child_stopped': True, 'outcome': 'reported', 'receipt': {'error': None, 'evidence': {'authenticated_menu': True, 'connected': True, 'credentials_submitted': False, 'local_stopped': True, 'proof_prepared': True, 'signoff_confirmed': True, 'signoff_submitted': True, 'signon_form': True}, 'ok': True, 'scenario': 'seeded_signon', 'version': 1}}]}}).json` にR2の結果を記録します。
