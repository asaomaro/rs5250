# 検証記録 — VT端末のRust移植

## T1。寸法とTelnet

全分割点、方向別の受諾と拒否、TTYPE候補、NAWSの最新寸法とエスケープ、IBM i向けの申告、非BINARYのCR、SBの上限と破棄を合成した。共有NEW-ENVIRONは明示順序・重複・未定義名・両方のエスケープ、応答側上限を確認した。行・列の上限に加えてセル積を検証した。

LinuxとWindowsネイティブでVT 12件、TN3270 client 96件、base 13件が各々通過し、失敗と無視は0件。Linuxは3クレート、WindowsはVTのClippyを通過。隔離ツリーでセル積、BINARYの受信方向、NAWSのIAC二重化、SB割当ての開放、未定義名の保持を一つずつ戻すと各1件が失敗した。

純粋なVT Telnetの入口を呼ぶLinuxの一時バイナリで、空のPATHから指定実機への平文接続を2回行った。VT220、IBM iの環境、ECHO/SGA、BINARY無し、固定ラベルを含むANSI初期画面を確認した。いずれも入力せずローカルで終了した。画面の投影、製品clientとWindowsの新規実機は後続の検証。 [結果](verification/telnet-t1.json)

## T2。文字変換

UTF-8、Shift_JIS、EUC-JPの往復と単体ISO-2022-JPの受信を全分割点で検査した。先頭BOM、途中の不正・未完文字、容量超過の拒否、本文を返さない診断、置換件数を確認した。バイト候補から得たShift_JIS 9,398文字とEUC-JP 13,303文字は、Rustの公開入口で再符号化して各2回往復した。外字1,880個は元の2バイトまで一致する。 [結果](verification/codec-t2.json)

LinuxとWindowsネイティブでVT各20件とClippyが通過し、失敗・無視0件。隔離ツリーで分割の保持、初回BOM、JIS X 0212、文字の損失通知、容量、外字を一つずつ崩すと6件とも回帰試験が失敗した。

## T3。制御列と印字

新規の合成ストリームを全分割位置で走らせ、C0、ESC、CSI、OSC、DCSと印字の順序、指定C1、未完文字を検査した。既定のUTF-8・Shift_JIS・EUC-JPではC1と数値が重なる文字のバイトを復号側へ渡す。32個の引数、コロン各8項、数値65,535と256バイトのヘッダーの各境界を確かめた。超過した入力は該当バイトから副作用を抑止し、後の終端やESCで次の処理に戻る。OSC/DCSの8 KiB、BEL・STと取消、完結していない文字列の破棄、診断に本文・引数を含めないことも確認した。

Linux／Windowsネイティブで各30件とClippyが通過し、失敗・無視0件。隔離ツリーで上限、先行バイトの解釈、取消と診断を一つずつ崩し9件とも検出した。独立再点検は0件。 [結果](verification/parser-t3.json)

## T4。物理セル、代替画面と履歴

全角文字の対、移動と消去・挿入・削除・切詰め、狭い表示と遅延折り返しを検証した。tmuxの固定表示を各2回取得し、右端の遅延折り返し、右に1桁のときの全角折り返し、自動折り返しを無効にした右端での結合先を確認した。

主画面の行の上限と保持セル数、0行保持時の累計、領域と代替画面の非登録、主画面と代替画面の同時リサイズ、見えている主画面のカーソルを保つ行移動を検査した。隠蔽セルの基底文字・結合文字は履歴も含めて公開投影で見えない。画面を新規に埋める桁は背景だけを保持する。

Linux／Windowsネイティブで各42件とClippyが通過し、失敗・無視0件。隔離した退行注入8件を検出し、独立再点検は0件。 [結果](verification/screen-t4.json)

## T5。制御、モード、属性と応答

パーサを通した合成入力でC0、カーソル、タブ、余白と原点、範囲編集と背景、G0/G1、複数SGR、分解形の濁点・半濁点、広幅の挿入と折り返しを検査した。1049繰返し、代替表示中の主画面リサイズと復帰、ANSI・DECモード、初期化、ベル、タイトル、未対応OSC、DAとDSR/CPRを確認した。表示作業上限では先に確定した印字を保持し、破壊を伴う次の命令の適用前に失敗する。

Linux／Windowsネイティブで各58件とClippyが通過し、失敗・無視0件。隔離した退行注入7件を検出し、独立再点検は0件。 [結果](verification/terminal-t5.json)

## T6。入力と純粋セッション

全20機能キー、修飾とアプリケーションモード、ANSI 20のEnter、文字変換と置換件数、貼り付けの改行と制御拒否、X10とSGRのマウス、実寸法を固定入力で確認した。キーと文字は画面を変更せず、ホストのエコーを受けて表示される。

自動応答直前に確定した表示、実際に消費した位置、応答前の通知、停止中に破棄した後続の未適用、全分割、終端時の最終文字、NAWSの再交渉と表示世代、3種の予算を確認した。効果枠が尽きても副作用のない命令は処理を継続し、受理できないTelnet返信の交渉情報は確定しない。画面の作業量がない場合は単純なカーソル移動も変更前に停止する。

Linux／Windowsネイティブで各75件とClippyが通過し、失敗・無視0件。隔離した退行注入10件を検出し、独立再点検は0件。 [結果](verification/session-t6.json)

## T7。ネイティブTCP、検証付きTLS、期限とペーシング

両OSの固定対向で平文TCPとTLSの画面、順序どおりの自動応答、利用者入力、途中EOFを確認した。TLSは3種類の証明書条件で拒否し、無応答ハンドシェイクは同じ開始期限で失敗した。静かな平文対向との接続は成立し、その後の待受け期限切れから再受信できる。

固定時計と書込みを制御した対向で、別々の送信呼出し、交渉応答の無待機、CR LFとCR NUL、IAC、始動前と途中の期限切れ、取消、部分書込み、NAWS失敗の確定表示、自動応答に失敗した場合の接頭通知を確認した。新しい送信の結果と以前の退役理由は別々に得られる。送信できなかったECHOや端末型の交渉は最後に確定済みの状態を保持する。

Linux／Windowsネイティブでclient各91件とClippy合格、失敗・無視0件。隔離した退行注入9件を検出し、独立再点検は0件。 [結果](verification/client-t7.json)

## T8。明示トレースと起動確認

有界トレースは実際の読み込みとローカルで書き込めた範囲を保持し、残容量で切れた時も通信を継続する。応答の全バイトを受理した後にflushが失敗しても、後続の画面は適用しない。合成再生でだけ応答完了を仮定する。固定対向の受信・送信と再生を、両OSでNode.jsが見えないビルドと起動の経路で検査した。

Linux／Windowsネイティブでclient各99件、既定各79件、Clippy、固定対向・レシート各5件に合格。隔離した退行注入は8件を検出した。指定実機は各OSで新規の平文接続を2回行った。24×80、VT220、ECHOとSGA、BINARY未合意、匿名入力カーソルと直下の資格情報ラベルを確認し、アプリケーション入力やトレースを使わずに終了した。TLSの合格は固定対向。資格情報入力以降とデスクトップ端末操作はこの実機検証の範囲外。

全体スモークの初回は既存SCSのWebKit横スクロールの可視判定で失敗した。固定対向を変更せず単独で再測定し、全体再実行は16本すべて通った。 [結果](verification/trace-t8.json)

## 横断点検の再試験

可視の基底文字に通常・隠蔽・隠蔽解除後の結合文字を順に受信し、画面とスクロール履歴の両方で可視の2文字だけを保持することを確認した。カーソルは元の物理桁に留まる。LinuxとWindowsネイティブのclient各100件とClippy、退行注入1件を確認。横断再点検の指摘0件。

## 正式テスト R1

対象は横断点検の修正を含む `22af3a3`。Cargoの全体回帰、VTの既定とclient、ビルド済み実行ファイルの空PATHでの再実行を行った。Cargoは延べ2,560件に成功し、失敗・無視0件。Linuxのworkspaceは2,000件。VT単独の既定各80件、clientと空PATH再実行が各100件。両OSの固定対向・レシート各5件、指定実機の新規匿名接続各2回、Clippyが通った。 [正式試験の結果](verification/formal-test-r1.json)

| 条件 | 判定と根拠 |
|---|---|
| AC1 | 合格。Telnetの全分割、方向切替、TTYPEとNAWS、明示IBM i環境、既存TN3270の回帰。両OSの実機初期画面でVT220、ECHOとSGAを確認。 |
| AC2 | 合格。UTF-8・Shift_JIS・EUC-JPの全分割と往復、単体ISO-2022-JPの受信、置換数、半角と全角。分解形の結合とSGR隠蔽の画面・履歴を検証。 |
| AC3 | 合格。固定入力で画面と履歴、モード、色、代替表示、カーソル、応答を確認。制御列と履歴、受信と作業予算の境界を確認。 |
| AC4 | 合格。20機能キー、修飾、入力モード、貼り付け、X10とSGR、表示リサイズとNAWS。固定対向で送信と応答を照合。 |
| AC5 | 合格。TCPとTLSの固定対向、証明書の信頼鎖・名前・時刻、期限、送達区分、取消、返信位置、EOFとペーシング。 |
| AC6 | 合格。両OSのNode.js無しビルドと起動、固定対向、明示トレースと合成再生、匿名実機各2回、用途を限定したレシート。 |

### 起動確認

```text
smoke: 20261120-native-vt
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
..................................
----------------------------------------------------------------------
Ran 34 tests in 1.760s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
...........
----------------------------------------------------------------------
Ran 11 tests in 0.040s

OK
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 9, "cancel_cases": 2, "passed": 15, "nodefree_child": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/display_session_probe --self-check
{"version":1,"ok":true,"network":false}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn5250_session_live.py
....
----------------------------------------------------------------------
Ran 4 tests in 0.002s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/tn3270_session_probe --self-check
{"ok":true,"scenario":"self_check","basic_tcp":true,"extended_tls":true,"query_reply":true,"edit_and_aid":true,"local_close":true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn3270_probe.py target/debug/examples/tn3270_session_probe
.......
----------------------------------------------------------------------
Ran 7 tests in 0.343s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/vt_session_probe --self-check
{"local_close":true,"ok":true,"ordered_reply":true,"replay":true,"scenario":"self_check","tcp":true,"trace":true,"user_input":true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_vt_probe.py target/debug/examples/vt_session_probe
.....
----------------------------------------------------------------------
Ran 5 tests in 0.528s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/printer_session_probe --self-check
{"version":1,"ok":true,"loopback":true,"report":true,"reply_flushed":true,"closed":true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
{"version":1,"ok":true,"display":true,"printer":true,"trace":true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
libEGL warning: DRI3 error: Could not get DRI3 device
libEGL warning: Ensure your X server supports DRI3 to get accelerated rendering
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 16 本)
```

### 失敗の証跡

正式R1では失敗が発生していない。T8準備時に既存SCSのWebKit検査が一時失敗し、固定対向を変更せず単独再測定と全体再実行で通過した。

```text
$ aidev smoke
{"ok":false,"error":"wheel_reveals_paint","case":"raw-paint","step":20,"stage":"verify"}
smoke: fail (exit 1, 16 本)
```

### 未検証の穴

- 実機の匿名初期画面は平文で検証した。ログイン以降の操作、実機TLS、長時間運用は検証していない。TLSはプライベートCAを使う固定対向で別に検証した。
- TauriとWebのVT操作、WindowsのIME、macOSの実機確認は親の統合範囲。

## T9。正式レビューの修正

DEC G0/G1の置換文字は1桁に収まり、直接入力した箱線と日本語のUnicode幅を保つ。固定対向のtmuxで物理桁、原点モードがオフの相対移動、余白の内外、失敗で状態を保つ余白指定、最下行での下端の丸めを各2回照合した。DA1とDA2をVT220相当の種類と実装済みの機能へ合わせ、実寸法は既存どおり所有側から変更する。

Linux／Windowsネイティブでclient各104件とClippy、退行注入7件を確認した。独立再点検は0件。 [結果](verification/display-attributes-t9.json)

## 正式R2の起動確認の失敗

```text
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
libEGL warning: DRI3 error: Could not get DRI3 device
libEGL warning: Ensure your X server supports DRI3 to get accelerated rendering
smoke: fail (exit 1, 16 本)
```

LinuxのWebKit検査はケース結果を印字しないまま終了した。先行する15コマンドとVTのRust試験、固定対向、指定実機の匿名接続は通過した。

同じSCS検査を、既存端末GUIテストがWSLで指定するソフトウェア描画とDMABUF無効の設定で単独実行したところ、4面85ステップが通過した。起動確認の再実行にも同じ環境を使う。アプリやSCSのコード、検査項目の変更はない。

## 正式テスト R2の再検証

対象はレビューの修正を含む `b246b8c`。AC1〜AC6を再検証し、Cargoは延べ2,588件成功、失敗・無視0件。Linux workspaceは2,004件。VT単独は両OSで既定各84件、client各104件、空PATHの2バイナリ各104件。固定対向とレシート各5件、指定実機の新規匿名接続各2回、Clippyが通過した。未検証範囲はR1を引き継ぐ。 [正式再試験の結果](verification/formal-test-r2.json)

### 起動確認

```text
$ LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 aidev smoke
smoke: 20261120-native-vt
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
..................................
----------------------------------------------------------------------
Ran 34 tests in 1.641s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
...........
----------------------------------------------------------------------
Ran 11 tests in 0.050s

OK
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 9, "cancel_cases": 2, "passed": 15, "nodefree_child": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/display_session_probe --self-check
{"version":1,"ok":true,"network":false}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn5250_session_live.py
....
----------------------------------------------------------------------
Ran 4 tests in 0.002s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/tn3270_session_probe --self-check
{"ok":true,"scenario":"self_check","basic_tcp":true,"extended_tls":true,"query_reply":true,"edit_and_aid":true,"local_close":true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn3270_probe.py target/debug/examples/tn3270_session_probe
.......
----------------------------------------------------------------------
Ran 7 tests in 0.317s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/vt_session_probe --self-check
{"local_close":true,"ok":true,"ordered_reply":true,"replay":true,"scenario":"self_check","tcp":true,"trace":true,"user_input":true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_vt_probe.py target/debug/examples/vt_session_probe
.....
----------------------------------------------------------------------
Ran 5 tests in 0.535s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/printer_session_probe --self-check
{"version":1,"ok":true,"loopback":true,"report":true,"reply_flushed":true,"closed":true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/replay_session_probe --self-check
{"version":1,"ok":true,"display":true,"printer":true,"trace":true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 16 本)
```

再実行の16本はすべて通過した。
