# 検証記録 — ネイティブアプリケーションの利用者と所有権

## 受け入れ基準

| 条件 | 根拠 |
|---|---|
| AC1 | 同じ起動設定から単体HTTPとTauriを実行した。ローカル、明示の認証、壊れた文書、二重起動、TTY入力拒否、単体の初期化・再起動を確認した。 |
| AC2 | 実KDF、未知IDと同じ失敗、アカウントの変更、最後の管理者、Cookieの期限と容量、Bearerの再起動と失効、本人の変更による失効、置換前失敗を確認した。 |
| AC3 | 管理者・一般利用者・匿名・ローカルのHTTP分岐、個人・共有・他者設定の読み書き、保存版の変更と再起動、残存個人データとID新規登録の衝突を確認した。信頼設定は共有を対象とし、ホスト資格情報は有無だけ取得できる。 |
| AC4 | 固定対向でHostとOrigin、重複資格情報、禁止される端末操作、端末生成元の失効、無関係な接続の継続を確認した。先行返信を止めた間の撤回は後続AIDを送信しない。公開先行と撤回先行を区別し、退役期限超過では公開と文書置換を止める。 |
| AC5 | 管理者は共有、一般利用者は自分の保存先を、各OSの実WebViewで選択した。合成ホストの入力、隠蔽欄、接続中のログアウトと画面・ホストの閉鎖を確認した。既存の標準・拡張のローカルフォームも再実行した。 |
| AC6 | API入力、アカウント文書、設定受付、Cookie、端末の容量、送達区分と終了確認を検証した。両OSでNode.js関連ツールをPATHから除いた単体CLIとWebViewを動かした。 |

## 検証範囲

T13のうちアプリケーションの認証・権限、設定と保存済みTN5250ディスプレイを対象にした。固定対向のTLSで名前に合う証明書を受理し、名前不一致を拒否して平文へ切り替えないことを確認した。未取得の端末接続が残る問題を、接続応答を読まずに閉じる実HTTPと、ホスト側で観測する閉鎖から検証した。

## 未検証の範囲

- T13のTN3270・VT、プリンター・ホストサービス、CLI・MCP・VS Code・HLLAPIの製品接続は後続で扱う。
- この範囲のホスト通信は合成対向を使用した。Windowsの入力はWebView2の入力経路と合成IMEイベント、LinuxはWebKitGTKとX11キーを使用した。日本語IMEのOS入力とmacOS実機は未確認。

## 失敗の証跡

正式試験R1の起動確認で、既存の負の対向が書込み時にOriginを送っていなかった。

```text
$ LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 aidev smoke
smoke: 20261120-native-application-authority
$ python3 scripts/native-smoke.py
Traceback (most recent call last):
  File "/workspaces/ts5250-rust/scripts/native-smoke.py", line 231, in <module>
    main()
  File "/workspaces/ts5250-rust/scripts/native-smoke.py", line 221, in main
    print(json.dumps(standalone(args.web_root, scratch / 'server-state')), flush=True)
                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  File "/workspaces/ts5250-rust/scripts/native-smoke.py", line 174, in standalone
    verify_http(ready['url'])
  File "/workspaces/ts5250-rust/scripts/native-smoke.py", line 164, in verify_http
    assert status == expected and 'error' in json.loads(body)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError
smoke: fail (exit 1, 17 本)
```

## 正式試験 R2

対象は `7724829`。実行ファイルは `48a77f4` のRustソースとWeb資産からビルドした。R2の差分は起動確認と記録で、RustとWeb資産の一致をGitで確認した。

| 実行 | Linux WSL | Windows x64 MSVC |
|---|---:|---:|
| 全クレート、全ターゲット、5つのネイティブ機能有効 | 2,044 | 2,042 |
| doctest | 71 | 71 |
| 6つのビルド済みテスト実行ファイルをNode.js無しPATHで再実行 | 72 | 70 |

延べ4,370件合格。失敗・無視0件。両OSで単体HTTPとTauri、例題のビルド、全クレートのClippyも通過した。単体HTTPの新規アカウント起動と再起動は各OSで通過。実WebViewは認証付き各2反復（管理者・一般利用者の接続・入力と接続中ログアウト）、無認証の標準・拡張各2反復。Windowsの既存起動ケース5つと、両OSの同一Origin・Origin無しの対向も通過した。 [固定分類と件数](verification/formal-test-r2.json)

R2で失敗は発生していない。R1の旧スモークは、正規Host・同一Originの未対応POSTと、Origin無しの拒否を両OSで検証する形に改めた。

## 起動確認

```text
$ LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 aidev smoke
smoke: 20261120-native-application-authority
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true, "settings_opened": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true, "settings_opened": false}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true, "settings_opened": false}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/native-authority-smoke.py
{"accounts": true, "cookie_revocation": true, "bearer_restart_and_revocation": true, "settings_restart_and_conflict": true, "node_tools_removed_from_path": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/pcml_native
{"prepared":true,"arguments":2,"frame_bytes":71,"network":false}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_program_probe --self-check
{"network":false,"ok":true,"pcml_programs":3,"scenario":"self_check","version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_program_live.py
..................................
----------------------------------------------------------------------
Ran 34 tests in 1.773s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
...........
----------------------------------------------------------------------
Ran 11 tests in 0.044s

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
Ran 7 tests in 0.256s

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
smoke: pass (exit 0, 17 本)
```
