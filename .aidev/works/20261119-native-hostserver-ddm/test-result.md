# 検証記録 — IBM i DDMレコード書き込み

## T1。固定形式とレコード値

ACS合成と照合した固定文字（CCSID 37・273・939）、符号付き2・4・8バイト整数、パック／ゾーン、正のゼロ、型付きNULLの既定本文と指標を確認した。型付きレコードの本文を変えない末尾ゼロの調整、無効な小数部・幅・文字・NULLの拒否、渡した生本文の保持と明示的な借用、形式名・本文・値の既定表示での秘匿を検査した。

LinuxとWindowsネイティブの既定featureは各552件・60バイナリ、clientは各1,010件・63バイナリ。各構成の追加は5件、失敗・無視0件。Linuxのclient全ターゲットClippyと独立点検も通過した。

## T2。DSSの物理長と相関

独立したACSの合成値と実機交渉の投影で通常ヘッダー、継続の先頭・途中・末尾、同一要求の連鎖を照合した。LL/CPは後ろまで構造を検査してから本文を借用する。未知長、切り詰め、異種、別相関、上限超過を検出し、S38BUFの追加u32長を有界に解釈した。

ACSの受信はSAMEフラグの有無より各DSSの相関値を照合する。隔離したツリーでSAMEフラグ必須へ戻す変更と、数値相関の照合を外す変更を別々に注入した。どちらでも `continuation_lengths_are_distinct_from_the_next_correlated_header` が1件失敗した。

Windowsで更新前の試験と再ビルドが重なり、先行する実行ファイルの使用中にLNK1104が発生した。実行を順番に整理して同じ製品ソースの試験をやり直した。実I/Oの期限・途中切断・取消は、DSSを利用するT3で検査する。

Linux／WindowsネイティブのHostserver clientは各1,016件・63バイナリ、失敗・無視0件、追加6件。Linuxの既定チェックとclient全ターゲットClippyが通過し、独立点検は0件。

## T3。専用認証・ピア固定

固定対向で、一般サインオン属性を取得して閉じ、同じピアのDDM専用ソケットにEXCSAT、ACCSEC、SECCHKを送る順序を検査した。レベル0〜4の機構と置換値、追加要素を許可する応答指標、平文・TLSの既定と明示ポートを確認した。DSSの物理継続と、別相関、不正な応答種別・機構・種、ホスト拒否、ヘッダーだけの上限超過、途中切断、期限・取消後の退役を確認した。

LinuxのNode.js無しPATHで既定の平文DDMポートへ新規接続を2回行い、専用認証とローカル終了を確認した。実機でファイル操作は行っていない。 [実機証跡](verification/native-ddm-session.json)

Linux／WindowsネイティブのHostserver clientは各1,022件・63バイナリ、失敗・無視0件、追加6件。Linuxの既定チェックとclient全ターゲットClippyが通過し、独立点検は0件。

## T4。指定メンバーの開閉

固定対向でACS合成の順次書込UFCB、DCLNAMと相関の一致、閉鎖で対象DCLNAMを使うことを照合した。Reply／ObjectのS38OPNFB、出力バッファ値0、要求数とホスト数の上限、別対象・異種・異相関・不正な本文幅・間隔・NULL位置を検査した。閉鎖は正しい相関と構造を持つseverity 0でだけ成立し、拒否、矛盾した診断、異相関、破棄後には接続を利用しない。実機の正の書込OPENとS38CLOSEは未確認。

S38OPNFBをObject型だけに絞る変更を隔離ツリーに注入すると、Reply型でも正しい相関、CP、対象、幅を持つ応答を受理する試験が1件失敗した。本体には注入していない。

Linux／WindowsネイティブのHostserver clientは各1,027件・63バイナリ、失敗・無視0件、追加5件。Linuxの既定チェックとclient全ターゲットClippyが通過し、独立再点検は0件。

## T5。単件・一括書込みと送達

実ACSの合成バイトと固定対向を使い、S38PUTMとS38BUFの長さ・フラグ・DCLNAM・相関、1件と複数件、ACSが出す本文・余白・NULLマップを検査した。空入力、末尾の別形式、入力量上限を最初の送信より前に検査し、後続要求の相関番号も照合した。肯定応答は完全な単独のS38IOFBで確認する。別相関、構造不備、切断、肯定に続く拒否、次の送信前の上限不足、S38BUF送信中の期限・取消では、確定した接頭行・結果不明のバッチ・未送信の末尾を個別に確認した。送達が不明なソケットは退役し、固定対向で自動の再送がないことを確認した。実機の書込みは未確認。

書込み全体の受信残量の更新を隔離ツリーから取り除き、受信DSSの上限に達した後の送信停止を検査する試験が1件失敗することを確認した。本体には注入していない。

Linux／WindowsネイティブのHostserver clientは各1,033件・63バイナリ、失敗・無視0件、追加6件。Linuxの既定チェックとclient全ターゲットClippyが通過し、独立再点検は0件。

## T6。ビルド済み検証入口と実機

Program probeの `ddm` は専用認証とローカル終了までを実行する。入力にシステムCCSIDを要求し、任意のDDMポートを指定できる。ビルド済み固定対向で、成功時と認証拒否時のDSSの順序・固定レシート・直後のEOF、対象名や書込入力・不正なポート／CCSIDを検出した時の未接続を確認した。Python契約では入力とレシートの項目、成功した接頭工程と失敗分類、失敗直後の反復停止を確認した。

Linux／WindowsネイティブでNode.js無しのビルド済み入口をそれぞれ2回新規起動した。既定の平文DDMポートで各2回、専用認証とローカル終了を確認した。Windows初回のWSL相互運用は受け付けタイムアウトとなり、有効なWSL interop経路でネイティブビルドから再実行した。既存ACSでは専用認証・終了と、別接続の読み取り専用不在応答を高位と直接経路の各2回で確認した。正の書込み用メンバーオープン・書込み・S38CLOSE・TLSの実機は未確認。 [native実機証跡](verification/native-ddm-compiled-live.json) [ACS実機証跡](verification/acs-ddm-readonly.json)

Linux／WindowsネイティブのHostserver clientは各1,035件・63バイナリ、失敗・無視0件。追加はビルド済み対向の2件。LinuxのClippy、両OSのNode.js無しのPython契約各34件と独立点検が通過した。

## 正式テスト R1

製品ソースは `0007480`。Cargoは両OSで延べ5,562件通過し、失敗・無視とも0件。両OSでビルド済み63バイナリをNode.js無しで直接再実行した。 [試験集計](verification/formal-test.json) [ビルド済み実機結果](verification/native-ddm-compiled-live.json)

| 構成 | Linux | Windowsネイティブ |
|---|---:|---:|
| 既定feature・全ターゲット | 558 | 558 |
| EBCDIC・全ターゲット | 33 | 33 |
| client feature・全ターゲット | 1,035 | 1,035 |
| 既定feature doctest | 49 | 49 |
| client feature doctest | 71 | 71 |
| ビルド済みのNode.js無し再実行 | 1,035 | 1,035 |

両OSでHostserverのexamplesビルド、Clippy、Node.js無しのPython契約各34件を通過した。Linuxでworkspaceビルド、smoke用examples、fmtも実行した。既存のProgram smokeはDDMの入口が使うオプション準備とPythonの閉じた契約を実行するため、起動確認コマンドはそのまま使用した。通常のDDM入口はビルド済み固定対向と両OSの反復実機で起動した。

### 失敗の証跡

この正式ラウンドでは失敗が発生していない。

### 起動確認

```text
smoke: 20261119-native-hostserver-ddm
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
..................................
----------------------------------------------------------------------
Ran 34 tests in 1.728s

OK
...........
----------------------------------------------------------------------
Ran 11 tests in 0.136s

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

### 受け入れ基準ごとの判定

- AC1 pass。共通サインオンによるピア選定、専用3交換、レベル0〜4、追加要素条件、拒否・異相関後の退役を検査した。既定の平文DDMで専用認証とローカル終了を両OSそれぞれ新規2回確認した。
- AC2 pass。固定CHARの列別EBCDIC、整数、パック／ゾーン十進、型付きNULLと生値の型・幅・精度、異形式と作業上限の送信前拒否を検査した。ACS合成で本文・0余白・NULLマップを照合した。
- AC3 pass。明示した対象と固定形式のオープン、レコード・接続の所有、単件と複数件の分割、確定後に同じDCLNAMで閉じる経路を固定対向で検査した。ACSでは別接続の読み取り専用不在OPENを高位と直接の各2回で確認した。
- AC4 pass。実ソケットの固定対向で絶対期限、出力全事前検査、累積の受信上限、肯定に続く拒否、異相関、途切れ、期限切れと取消を検査した。確定済み・結果不明・未送信の範囲と、退役後の自動再送なしを確認した。
- AC5 pass。認証・識別子・行・診断の既定表示と固定レシート、入力拒否、上限とプロセス終了の契約を検査した。実機は工程の固定分類のみを残した。
- AC6 pass。両OSの通常・Node.js無しのバイナリとPython契約、およびACSとnativeの反復実機を確認した。書き込みは固定対向で検証し、実機の未確認範囲を記録した。

### 未検証の穴

正の書き込み用メンバーOPEN、単件・バッチの書き込み、S38CLOSE、TLS、レベル4・追加要素は実機で未確認。書込みとメンバー閉鎖の実機確認には専用の試験対象が必要。アプリのカタログによる列取得、HTTP・MCP・GUIへの結線と認可は親の統合へ引き継ぐ。
