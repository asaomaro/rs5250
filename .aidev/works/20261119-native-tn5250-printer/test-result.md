# テスト結果 — TN5250プリンターセッション

## T1. プリンターGDSと生ジョブ境界

LinuxとWindowsネイティブMSVCで、TN5250の既定feature 383件、client feature 413件がそれぞれ通過しました（各29ターゲット、失敗・ignored 0件）。両OSでclient Clippyが通過し、Linuxでfmtを確認しました。

ACSの合成結果に基づく新規6件で、変動ヘッダー幅4・5・6・10、固定位置の開始診断、正常応答2種のTelnet終端、0x40、CLEARの部分ジョブ、空EOJ/CLEAR、厳密な0x08、0x18、保持上限と拒否後の先行データを確認しました。0x18に本文0x00を持つ場合も、ACSの二つの経路でデータとして扱われることを追加観測しました。

診断を変動ヘッダー基準へ戻す、EOJをビットマスクだけで判定する、未変更レコード後の応答を失う変異がそれぞれ対象試験で失敗し、変異を戻した6件は通過しました。`verification/t1-mutations.json`。このタスクは純粋なGDS処理です。TCP/TLS、実機出力、SCSの復号と後続ジョブは以降で確認します。

## T2. SCSの途中末尾とHPT

LinuxとWindowsネイティブMSVCでSCS・TN5250のclient＋printer全36ターゲット各438件が通過しました。失敗・ignoredは0件。両OSのClippy、Linuxのfmtも通過しました。

従来のSCS復号が返すページを保ったまま、命令10形態とDBCSペアの途中末尾を新しい結果から識別しました。完全なジョブは全6分割位置で同じページと生データ、CLEARは途中末尾の明示と既読ページ、HPTはそのままのバイト列になります。同じSCS decoderはSPCCを後続ジョブへ保持し、別のdecoderには引き継がれません。GDSと別個にSCS入力の上限を検査しました。`printer` のみの通常依存にはSCSが加わり、ネットワーク依存は現れません。

SCS途中末尾の状態を捨てる変異と、途中のSCSを通常EOJとして受理する変異は対象試験で失敗し、元に戻した13件は合格しました。`verification/t2-mutations.json`。

## T3. 直接通信路とプリンター会話

LinuxとWindowsネイティブMSVCのSCS・TN5250（client＋printer）全37ターゲットで各444件が成功しました。失敗・ignoredは0件。両OSのClippyとLinuxのfmtも成功しました。

新規の合成TCP/TLS対向6件で、DBCSのプリンター宣言、表示専用変数の除外、同一接続の装置名再候補、seedによる応答後の開始、未受理の診断、途中EOFと期限を確認しました。試験用TLSの検証付き通信路ではHPTをそのまま受信しました。TCPでEOJ保留の後から届いたCLEAR・FF・CLEARの順序と各返信を確認しました。SCSの途中末尾を含むEOJではデータ受理の応答だけを観測し、最終応答なしに終端しました。

表示確認変数を送る変異と、保留した応答が未送信でも後続へ進む変異を対象試験が検出しました。元のコードに戻した6件は合格しました。`verification/t3-mutations.json`。

## T4. アプリのプリンターセッション

LinuxとWindowsネイティブMSVCのSCS・TN5250（client＋printer）全38ターゲットで各452件が成功しました。失敗・ignoredは0件。Clippyは両OS、fmtはLinuxで通過しました。

公開入口で、保留中に別受信で届いたCLEAR・FF・CLEARの応答順、明示取消と送信済みの分離、同一トークンの競合、別接続の同番号、EOF・期限、保留と公開キューの上限を検査しました。Telnetの未完入力を保留中に揃えられること、後続のレコードを保留したまま返答しないことも確認しました。容量5バイトの合成通信路で応答を途中まで送り、明示停止とruntime破棄の両方で終端と確定済み判断・送信不明を確認しました。

R1の上限漏れは同一受信にEOJと未完SB64バイトを入れて再現しました。修正前には出力操作権を発行しました。修正後は保留上限で終了し、データ受理に対応する応答だけを観測しました。接続同一性と途中送信のマーカーの変異も検出し、元へ戻した235件は成功しました。`verification/t4-mutations.json`。

## T5. ネイティブ公開入口

LinuxとWindowsネイティブMSVCの同じ公開入口から、Node.jsなしPATHで合成の開始・SCS帳票・確定判断・応答flush・ローカル終了を観測しました。新しいexampleを含む全39ターゲット各452件が合格し、両OSでClippy、Linuxでfmtが通過しました。`verification/t5-loopback.json`。

現在の検証環境に実機の専用プリンター装置と専用帳票の条件が無いため、このタスクからホストへプリンター接続や出力を実行していません。実機の装置・帳票・出力先を用いた確認は親に未完了として残します。

## 正式テスト

| 構成 | Linux | Windowsネイティブ MSVC |
|---|---:|---:|
| workspaceの既定featureと全ターゲット | 1055 | 1053 |
| workspaceのclient・printer featureと全ターゲット | 1403 | 1401 |
| Node.js無しPATHでのコンパイル済み試験の再実行 | 485 | 483 |
| hostserverのdoctest | 49 | 49 |

正式承認は既定・任意feature・Node.js無し再実行の延べ5880件です。失敗とignoredは0件です。両OSのworkspace・必要examplesとClippy、Linuxのfmtが通過しました。Linuxの専用Xvfbで `aidev smoke` の11コマンドが成功しました。両OSのプリンターの公開入口の確認は `verification/t5-loopback.json` に記録しました。

| 基準 | 判定と根拠 |
|---|---|
| AC1 | pass。ACSの固定開始診断・変動ヘッダー、プリンター宣言と同じ接続の装置再候補、表示側の回帰 |
| AC2 | pass。二形式のEOJ、CLEAR、SCS/HPT、断片、途中末尾、独立したジョブとSPCC |
| AC3 | pass。受理と送信の分離、取消と後着順、途中送信、期限とEOFを合成対向で確認 |
| AC4 | pass。開始時と保留中の上限、公開枠、接続をまたいだトークン、旧判断と終端、診断の秘匿 |
| AC5 | pass。表の両OS、Node無し再実行、公開入口と実機の実行条件。外部ホストでのプリンター接続・帳票受信は未確認 |

実機プリンター装置の設定、専用の実機帳票、物理出力は条件未成立で検証していません。OSの印刷画面、PDF、Tauriの帳票操作、macOS実機は後続または未確認です。

### 起動確認

```text
smoke: 20261119-native-tn5250-printer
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
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 11 本)
.....................
----------------------------------------------------------------------
Ran 21 tests in 1.735s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.067s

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
