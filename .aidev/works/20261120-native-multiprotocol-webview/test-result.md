# 検証記録 — TN3270とVTのネイティブWebView接続

## 受け入れ基準

| 条件 | 検証結果 |
| --- | --- |
| AC1 | LinuxとWindowsでRustサーバーとTauriをNode.jsがPATHに無い状態でビルドした。Rust設定APIのCAS、種別とオプションの検証、共有と個人の参照、従来のTN5250設定を試験した。実WebViewで管理者が共有、一般利用者が自分のTN3270・VTを選んだ。 |
| AC2 | 合成3270対向でモデル5の代替寸法、保護・非表示欄、元の位置、編集・欄移動、ホストロックとAIDを照合した。各OSのWebViewから可視・非表示欄の入力を行い、AIDと両方の入力を対向で受信した。 |
| AC3 | 合成VT対向でRGB、全角幅、隠蔽、カーソル、代替画面、連続入力・機能キー・貼り付けを照合した。NAWSを受諾した対向で80列超の指定と変更を受信し、実WebViewでも変更前後のキャンバス両辺を照合した。HTTP側では最大65,536セルも検証した。 |
| AC4 | 3プロトコルの混在で同じ所有者枠を使い、共通の権限と状態を通ることを確認した。公開済みの版、VTの交渉だけで変わる入力版、失効・未取得・切断、処理中の本文枠と引渡しを固定対向と単体試験で確認した。 |
| AC5 | 名前と信頼元が合うTLS、名前不一致、信頼元不一致、平文をネイティブで照合した。失敗時に平文への再接続を行わない。ローカルHTTP、独立WebKitGTKブラウザー、両OSのTauriで端末の操作を行った。 |
| AC6 | ACSのクラスを確認し、ネイティブクライアントの合成対向・固定実機の先行測定と照合した。今回のRust HTTP入口でも、各OSからTN3270・VTの匿名の初期画面を各2回確認して接続を閉じた。端末操作やサインインは送信していない。 |

[実WebView、独立ブラウザー、実機のレシート](verification/paired-and-live.json)

## 操作試験の範囲

LinuxはWebKitGTKとX11キー、隔離したX11のクリップボードで試験した。Windowsはネイティブ x64 MSVC と実WebView2で、入力、合成のIMEと貼り付け、表示サイズを確認した。WindowsのOSクリップボードと日本語IMEの実操作、macOS、匿名初期画面以降の実機入力は未確認。LinuxのChromeは単純なローカルHTTP対向でもナビゲーションが完了しなかったため、独立ブラウザー試験はWebKitGTKで行った。

## 正式試験

| コマンド群 | Linux | Windows |
| --- | ---: | ---: |
| ワークスペースの全ターゲット | 2,058 | 2,056 |
| ドキュメントテスト | 71 | 71 |
| Node.jsをPATHから除いたコンパイル済み製品テスト | 81 | 79 |

合計は延べ4,416件。失敗と無視は0件。両OSでClippyの警告をエラーとして実行し、全サンプルをビルドした。

Linuxの固定対向を使い、利用者8人が3種類を混在させて32接続を使用した。枠を使っていない9人目は接続を拒否され、既存接続が退役した後に接続できた。

[正式試験の数値](verification/formal-test.json)

```text
$ LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 aidev smoke
smoke: 20261120-native-multiprotocol-webview
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true, "settings_opened": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true, "settings_opened": false}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true, "settings_opened": false}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/native-authority-smoke.py
{"accounts": true, "cookie_revocation": true, "bearer_restart_and_revocation": true, "settings_restart_and_conflict": true, "node_tools_removed_from_path": true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/native-multiprotocol-live.py --self-check
{"anonymous_prompt_classifier": true, "network_used": false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/pcml_native
{"prepared":true,"arguments":2,"frame_bytes":71,"network":false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
..................................
----------------------------------------------------------------------
Ran 34 tests in 1.988s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
...........
----------------------------------------------------------------------
Ran 11 tests in 0.048s

OK
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 9, "cancel_cases": 2, "passed": 15, "nodefree_child": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/display_session_probe --self-check
{"version":1,"ok":true,"network":false}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn5250_session_live.py
....
----------------------------------------------------------------------
Ran 4 tests in 0.003s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/tn3270_session_probe --self-check
{"ok":true,"scenario":"self_check","basic_tcp":true,"extended_tls":true,"query_reply":true,"edit_and_aid":true,"local_close":true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn3270_probe.py target/debug/examples/tn3270_session_probe
.......
----------------------------------------------------------------------
Ran 7 tests in 0.370s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/vt_session_probe --self-check
{"local_close":true,"ok":true,"ordered_reply":true,"replay":true,"scenario":"self_check","tcp":true,"trace":true,"user_input":true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_vt_probe.py target/debug/examples/vt_session_probe
.....
----------------------------------------------------------------------
Ran 5 tests in 0.530s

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
smoke: pass (exit 0, 18 本)
```
