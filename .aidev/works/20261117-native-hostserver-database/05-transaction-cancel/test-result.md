# テスト結果 — Databaseのtransactionと取消

## T1. 型付き設定と初回接続

LinuxとWindowsネイティブMSVCのhostserver default各544件、client各837件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHでclientの62本、837件を各OSで再実行しました。client examples、Clippy、fmt checkも成功しました。

TCPループバックで5種類の分離レベルと自動コミットのON/OFFを独立に組み合わせ、0x380eのparser値、0x3824とtrue-auto mode2宣言、合意済みAPI値を照合しました。要求した分離レベルと最終属性が不一致のときは、先行する属性設定の応答を数え、取得済み診断を保持して接続を閉じます。自動コミットは先行した確認済み要求に基づき、最終属性にないechoを想定しません。

独立点検指摘0件。自動コミットの強制、分離レベル値、最終属性の照合、見せる設定値の4変異を実行時失敗で検出し、復元後に全試験を実行しました。証跡は `verification/t1-linux.json`、`verification/t1-windows.json`、`verification/t1-mutations.json` です。実ホストでの設定変更と境界動作は未確認です。


## T2. 境界前の解放と操作予算

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各838件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.js無しのPATHで各OSのclient 62本、838件を直接実行しました。client examples、Clippy、fmt checkも成功しました。

cleanupの必要フレーム4件と次の要求／返信2件を合わせて検査しました。上限5では全体を未送信かつ会話Readyで拒否し、その会話で単独のclose_allは成功しました。上限6では同じownerで解放応答2件を確認し、後続用の2フレームを残し、さらに1フレームを追加すると上限に達しました。後続のcommit／rollbackのwireはT3で結線します。

点検で実行手順の移動時に既存locator応答判定の定義が欠け、復元時に旧ownerの定義が重複したことを確認しました。両方を訂正し、応答判定は差分前と同一、owner定義は一箇所と確認しました。既存のKnownGone、部分結果、期限・future破棄、私有資源と接続閉鎖の回帰も成功しました。独立点検の上限2ラウンドに達したため、最終訂正後の再点検は横断点検／正式レビューへ委ねます。

後続枠の計上、確定資源の回収、解放応答件数の3変異を実行時失敗で捕捉し、完全復元後に行列を実行しました。証跡は `verification/t2-linux.json`、`verification/t2-windows.json`、`verification/t2-mutations.json` です。


## T3. 明示commitとrollback

Linux・WindowsネイティブMSVCのhostserver default各544件、client各843件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト62本、843件を直接実行しました。client examples、Clippy、fmt checkも成功しました。

TCPループバックでcommit 0x1807／rollback 0x1808のORS、control RPB、hold無しのCPを独立のliteralで照合しました。先行するlocator、cursor、statementの確認済み解放後だけに境界要求を送り、解放済みresultとLOCへの追加要求を入力前に拒否しました。全体がフレーム上限に入らなければ未送信かつReadyです。途中のcleanupが失敗したときは境界要求に進まず、先行ackと失敗側の診断を保持します。境界が拒否または不明になっても、確認済みのcleanupと境界応答を保持しました。

最初の絶対期限をcleanupから境界へ引き継ぎ、遅い境界応答でTimeout、送信後のfuture破棄で実socketの閉鎖を確認しました。独立点検は指摘0件。先行順序、rollback、hold、cleanup保持、応答CP、期限の6変異を実行時失敗で捕捉し、完全復元後に行列を実行しました。証跡は `verification/t3-linux.json`、`verification/t3-windows.json`、`verification/t3-mutations.json` です。

nativeの境界応答は通常検証の合成peerによる証拠です。ホストの業務データが復元されたこと、実機でのprepared再利用、動的設定変更、および取消はこのタスクの結果から断定しません。


## T4. 動的transaction設定

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各847件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト62本、847件を直接実行しました。client examples、Clippy、fmt checkも成功しました。

手動でのSQL実行が確認済みのとき、自動コミットを有効にする要求はcleanup → commit → 設定 → 最終属性取得の順です。未実行の手動設定と、明示rollbackで手動transactionが終わった場合は、追加commit無しで設定を送りました。実機のSourceが使う0x1f80とE8/D5、独立した分離レベル値、既存の0x1f81からの最終照合をループバックで確認しました。設定応答に属性レコードが無い場合は確認済みserver codecを使って診断を解釈し、最終取得でもレコードが無い状態は許しません。

commit後に設定が拒否された場合は確定済みcommitを保持しました。設定後に再取得の分離レベルが一致しない場合はcommitと設定の肯定応答を両方残し、実socketを閉じ、新設定を公開しませんでした。上限9に対してcleanup、commit、設定、確認の必要数10が入らない場合は、最初のcleanupを送らず旧設定と会話Readyを保ちました。

独立点検は指摘0件。手動活性、不要commit、明示終了、最終echo、各先行応答、全frame上限、設定応答のcodecの8変異を実行時失敗で捕捉し、完全復元後に行列を実行しました。証跡は `verification/t4-linux.json`、`verification/t4-windows.json`、`verification/t4-mutations.json` です。nativeの実ホストでの設定変更と業務データの効果は未確認です。


## T5. 取消対象と制御接続の照合

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各850件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト62本、850件を直接実行しました。client examples、Clippy、fmt checkも成功しました。

最終初期属性の機能レベルが5未満、job fieldがゼロのみ、空白のみ、またはNULを含む場合、通常のSQL接続を保ち取消を無効にしました。別の準備元、別peer、別サービスの制御接続は送信せず閉じ、対象接続は維持しました。設定更新後も、初回に確認したフィールドの全バイトを小文字と末尾空白込みで保持しました。6変異が実行時に失敗し、ソースの完全復元と両OSの行列を確認しました。証跡は `verification/t5-linux.json`、`verification/t5-windows.json`、`verification/t5-mutations.json` です。独立点検は指摘0件です。実ホストへの取消送信と送信後の効果は未確認です。


## T6. 操作寿命と取消lease

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各854件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト62本、854件を直接実行しました。client examples、Clippy、fmt checkも成功しました。

一つの操作に一枚のticketを発行し、未pollの破棄、正常完了、Active中の破棄で同じepochを失効させました。別のepochをActiveにしても旧ticketはStaleです。独立したDrop observerで、inner futureの破棄前にepochが失効することを確認しました。SQL実行の応答後に制御leaseを保持し、接続がReadyのまま後続execute、fetch、prepare、次結果、LOB作成、cleanup、transaction変更を送信前に拒否しました。制御leaseが解放されれば、元の結果のfetchを続けられます。Active中に取消の送信開始を記録したfetchは、元の行を返した時点で実socketを閉じ、次操作にもEndJobにも使いませんでした。

7変異を実行時失敗で捕捉し、ソースを完全復元しました。証跡は `verification/t6-linux.json`、`verification/t6-windows.json`、`verification/t6-mutations.json` です。独立点検は指摘0件です。取消パケットそのものはT7の検証対象です。


## T7. 専用制御接続の取消要求

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各856件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト62本、856件を直接実行しました。client examples、Clippy、fmt checkも成功しました。

同じClientで認証済みの別Database接続を使い、0x1f80の初期属性を確認してから0x1818を一度だけ送信しました。CP3826に、初回の対象属性に含まれたCCSIDと元の26バイトを渡すことを検査しました。受理応答ではCancelRequested、制御接続のEndJobと終了状態、元SQLはそれぞれ独立です。取消拒否は確認済みの設定と診断を保持します。設定段階の拒否と、EndJobを含む全5フレームの予算不足では、取消は送信せず元の接続を維持しました。

独立点検R1の1件は、送信前に未使用の認証応答を解放して修正しました。R2は指摘0件です。7変異の実行時失敗と完全復元を確認しました。証跡は `verification/t7-linux.json`、`verification/t7-windows.json`、`verification/t7-mutations.json` です。TCP相手を同期しての競合・部分送信の検証はT8、実ホストでの中断の有無は未確認です。


## T8. 応答順序と部分送信

LinuxとWindowsネイティブMSVCでhostserver default各544件、client各865件、ドキュメント各49件とclientドキュメント各70件が成功しました。Node.jsの無いPATHで各OSのclientテスト62本、865件を直接実行しました。client examples、Clippy、fmt checkも成功しました。

2本の所有TCP接続と同期barrierで、設定中の元SQL完了と破棄、先着と遅延の両応答順、制御futureの設定中破棄、取消の部分書き込みと期限切れ・破棄、受理後のEndJobの部分書き込みを確認しました。制御設定後に元のSQLが完了済みなら取消は未送信で終わり、lease解放後に同じstatementを続けられました。部分送信の後も元の結果を返し、対象socketは閉じました。descriptor応答は保持し、続く実行送信は抑止しました。設定に時間を使った場合、取消応答待ちは同じ開始時の期限で終了しました。

LOB長さ・読み取り・書き込み・truncate・明示解放、テキスト読取りが制御lease中に要求を送らず、解放後に元のlocatorを使えることを確認しました。取消送信開始後の再利用拒否は、元の接続のEOFを観測して検証しました。送信直前の再照合、対象の後続送信、部分送信後の状態、絶対期限、EndJobの結果、LOBの入口の6変異が実行時に失敗しました。ソースは完全復元済みです。証跡は `verification/t8-linux.json`、`verification/t8-windows.json`、`verification/t8-mutations.json` です。独立点検は指摘0件です。

06と親の実機検証に向けて、元のSQL結果、制御へのCancelRequested、制御ソケット終了を個別に観測する契約を引き継ぎます。Source同等の要求形式と有界なnative loopbackを確認しました。実ホストでの中断・副作用の有無、logged表のrollbackによる復元は未確認です。F59で処理結果が不明になった操作は再実行しません。


## 子05の正式テスト

| 構成 | Linux 合格 / テストバイナリー数 | Windows MSVC 合格 / テストバイナリー数 |
|---|---:|---:|
| workspace default / all-targets | 988 / 106 | 987 / 106 |
| workspace client / all-targets | 1309 / 108 | 1308 / 108 |
| hostserver defaultドキュメント | 49 / 1 | 49 / 1 |
| コンパイル済みhostserver client・Node.js無し | 865 / 62 | 865 / 62 |

オフライン固定依存のworkspace build、SCSとhostserver clientのexamples、workspace client Clippy、fmt checkが成功しました。全構成の失敗とignoredは0件です。OS間でdefault/clientのテスト名と出現回数を照合しました。既存のUnix限定シンボリックリンク検証はLinuxで1件実行しました。工程の合格件数6322は、両OSのdefault、client、Node.js無し再実行の合計です。同じ試験を構成ごとに数えています。

証跡は `verification/formal-linux.json`、`verification/formal-windows.json`、`verification/formal-platform-difference.json` です。

## 受け入れ基準ごとの判定

| 基準 | 子05の確認範囲 |
|---|---|
| AC1 | Rustの新規設定と絶対期限。取消は準備元・選択peer・Databaseサービスが一致した独立認証済み会話に限定 |
| AC2 | 既存のprepare、execute、fetch、nextと元SQLの結果を保持。descriptor後に取消が送られた場合の次送信抑止を確認 |
| AC3 | SQL scalar・EBCDICのworkspace回帰。型の実機対照は06と親へ引き継ぎ |
| AC4 | 境界前のlocator・cursor・statementの確認済み解放、制御lease中のLOB拒否、解放後の再利用を確認 |
| AC5 | commit、rollback、設定、取消を互いに独立したreceiptとして確認。部分送信、競合、破棄と送信後の再利用禁止を確認 |
| AC6 | 全体期限、操作と保持の上限、実接続の終了、両OSでNode.js無しの再実行を確認 |
| AC7 | 両OSのworkspaceと既存起動。実機の別経路対照、公開probeと操作手順は06と親へ引き継ぎ |

## 失敗の証跡

この正式ラウンドは失敗0件です。

## 起動確認（smoke）

Rustライブラリー変更の回帰として、既存5本を専用Linux Xvfbで実行しました。

```text
smoke: 20261117-native-hostserver-database/05-transaction-cancel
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
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 5 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.751s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

## 未確認範囲

native実ホストのrollbackによるlogged表の復元と取消による処理中断・副作用は未確認です。実機対照は権限と所有が確認できる固定シナリオへ限定します。Windows GUIのSCSフォーカス、macOS、IME、OS clipboard、実印刷も未確認です。これらはテスト実行時のignored件数に含めていません。
