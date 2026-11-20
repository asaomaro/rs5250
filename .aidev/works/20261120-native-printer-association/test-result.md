# テスト結果 — ネイティブ5250端末と関連プリンター

## 受け入れ基準ごとの判定

| 条件 | 結果 |
| --- | --- |
| AC1 | 個人・共有の設定を保存し、装置名指定とプリンター設定指定を照合した。名前、異種端末、別スコープ、別ホスト、古い設定版を拒否。両OSのネイティブ単独サーバーを再起動し、両保存範囲と両方式の設定を再読込した |
| AC2 | 固定の表示対向が直接指定とホスト確定の名前を `IBMASSOCPRT` で受信。プリンターの名前確定前は表示TCPを開かず、空名・期限・初画面前の回線終了を拒否。プリンターTLSと表示TLSを別々に設定し、名前と信頼元のエラー、平文へ再接続しないことを両OSで照合した |
| AC3 | 同じ設定版・Grantの表示2件で回線を共有。独立プリンターの借用、使用中DELETE、未取得と失効、容量と値の公開、最後の回線解放を固定対向で検証した。過去のGrantの本文とハンドルの取得を拒否した |
| AC4 | Node.jsなしで両OSの実WebViewを各2回起動した。未関連端末と関連端末、SCSプレビュー、最新の端末入力への復帰とEnterの実ワイヤ、プレビュー表示中のログアウトと消去を照合した。Windowsでは実際の端末HTTP応答を保留する回帰を実行した |
| AC5 | ACS原典の起動順と合成TCP上の両回線を照合。Linux・Windowsをネイティブで実行した。物理プリンターを必要とする検証は親のT10-8に記録した |

[両OSのWebView結果](verification/association-webviews.json) / [保存の再起動結果](verification/settings-restart.json) / [ACSの起動とワイヤの根拠](research.md) / [設定・操作手順](../../../docs/reference/native-application-authority.md)

## 正式試験第1回（実装 `b99d0fe`）

| コマンド群 | Linux | Windows |
| --- | ---: | ---: |
| ワークスペース全ターゲット | 2,082 | 2,080 |
| ワークスペースのドキュメント試験 | 71 | 71 |
| Node.jsをPATHから除いたコンパイル済み製品試験 | 102 | 100 |

延べ4,506件合格。失敗0件、無視0件。双方でClippyを警告エラー扱いで実行し、ワークスペースのサンプルをビルドした。

全ターゲット・ドキュメント・Clippyの共通featureは `ts5250-hostserver/client,ts5250-tn5250/client,ts5250-tn5250/printer,ts5250-tn3270/client,ts5250-vt/client`。コンパイル済み製品試験は `ts5250-server` と `ts5250-desktop` のテストバイナリを収集し、Linuxは空のPATH、WindowsはSystem32のみのPATHで再実行した。

## 失敗の証跡

正式試験のこのラウンドでは失敗が発生していない。実装工程の差分点検と修正は[点検ログ](review.md)を参照。

## 起動確認（smoke）

製品の起動オプションに追加はない。関連付けの入口は、両OSのネイティブGUI向けの `scripts/terminal-webview-smoke.py --associated-printer` で個別に実行した。Linuxの基盤起動は共通の `aidev smoke` で実行した。

```text
$ LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 aidev smoke
smoke: 20261120-native-printer-association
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
Ran 34 tests in 3.874s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
...........
----------------------------------------------------------------------
Ran 11 tests in 0.202s

OK
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_probe.py target/debug/examples/hostserver_database_probe
{"read_only_cases": 2, "lob_cases": 2, "transaction_cases": 9, "cancel_cases": 2, "passed": 15, "nodefree_child": true}
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/display_session_probe --self-check
{"version":1,"ok":true,"network":false}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn5250_session_live.py
....
----------------------------------------------------------------------
Ran 4 tests in 0.008s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/tn3270_session_probe --self-check
{"ok":true,"scenario":"self_check","basic_tcp":true,"extended_tls":true,"query_reply":true,"edit_and_aid":true,"local_close":true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_tn3270_probe.py target/debug/examples/tn3270_session_probe
.......
----------------------------------------------------------------------
Ran 7 tests in 1.074s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/vt_session_probe --self-check
{"local_close":true,"ok":true,"ordered_reply":true,"replay":true,"scenario":"self_check","tcp":true,"trace":true,"user_input":true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_vt_probe.py target/debug/examples/vt_session_probe
.....
----------------------------------------------------------------------
Ran 5 tests in 0.687s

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

## 未検証の穴

- 専用実機プリンターと帳票での関連付け、実機プリンターへのTLS、物理出力。合成TCP/TLSとACS原典を照合し、実機条件を親T10-8に残した。
- Windowsのシステム印刷取消は手動プリンター作業で追跡する。この作業ではWebViewの関連帳票の操作を検証した。
- macOSの実機検証は環境がない。日本語のOS入力は親のOS操作検証で扱う。

## 第2回の失敗の証跡

Windows WebView2の関連切り替えで、表示に戻った後のEnterが想定した位置と1桁違った。

```text
$ python scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop.exe --account-server target/debug/ts5250-server.exe --associated-printer
python.exe : Traceback (most recent call last):
発生場所 \\wsl.localhost\Ubuntu\tmp\ts5250-association-t6-r2-nodefree-windows.ps1:37 文字:2
+  & $py @argsList *> ($prefix+$Stage+'.log')
+  ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
    + CategoryInfo          : NotSpecified: (Traceback (most recent call last)::String) [], RemoteException
    + FullyQualifiedErrorId : NativeCommandError

  File "\\wsl.localhost\Ubuntu\workspaces\ts5250-rust\scripts\terminal-webview-smoke.py", line 1605, in <module>
    main()
    ~~~~^^
  File "\\wsl.localhost\Ubuntu\workspaces\ts5250-rust\scripts\terminal-webview-smoke.py", line 1597, in main
    result = check(args.binary.resolve(), args.web_root.resolve(), profile, display_name, args.scrollbars,
                   args.account_server.resolve() if args.account_server else None,
                   args.multiprotocol, args.printer, args.printer_io, args.printer_download_only,
                   args.associated_printer)
  File "\\wsl.localhost\Ubuntu\workspaces\ts5250-rust\scripts\terminal-webview-smoke.py", line 1488, in check
    verify_associated(browser, child, origin, listener.getsockname()[1],
    ~~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
                      printer_listener.getsockname()[1], host_events, printer_events,
                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
                      desktop_events, windows)
                      ^^^^^^^^^^^^^^^^^^^^^^^^
  File "\\wsl.localhost\Ubuntu\workspaces\ts5250-rust\scripts\terminal-webview-smoke.py", line 1392, in verify_associat
ed
    event(host_events, 'reply')
    ~~~~~^^^^^^^^^^^^^^^^^^^^^^
  File "\\wsl.localhost\Ubuntu\workspaces\ts5250-rust\scripts\terminal-webview-smoke.py", line 149, in event
    raise value
  File "\\wsl.localhost\Ubuntu\workspaces\ts5250-rust\scripts\terminal-webview-smoke.py", line 100, in host
    assert keyboard[:3] == bytes.fromhex('040bf1'), f'wrong Enter position or AID {keyboard[:3].hex()}'
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
AssertionError: wrong Enter position or AID 040af1
```

## 正式試験第3回（実装 `99e9a46`、試験入口 `b9a5996`）

正式レビューのGrant境界修正と、実WebView試験の入力受理・画面同期を対象に再検証した。全ライブラリのワークスペース行列は第1回に記録した。今回変更したサーバーとWebViewの入口を再実行した。

| コマンド群 | Linux | Windows |
| --- | ---: | ---: |
| サーバーの回帰 | 98 | 96 |
| Node.js無しPATHでのサーバーとデスクトップのコンパイル済み試験 | 102 | 100 |

延べ396件合格。失敗0件、無視0件。LinuxのサーバーとデスクトップのClippy合格。両OSの実WebViewを各2回再実行し、Windowsでは入力POSTの受理を確認してから帳票を往復し、入力した桁とEnterの実ワイヤを照合した。第3回の回帰試験で失敗は発生しなかった。

### 第3回の起動確認（smoke）

```text
$ LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 aidev smoke
smoke: 20261120-native-printer-association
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
Ran 34 tests in 1.723s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
...........
----------------------------------------------------------------------
Ran 11 tests in 0.053s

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
Ran 7 tests in 0.291s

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

## 正式試験第4回（`71e0e41`）

WebViewの認可処理と変更した操作試験を対象に再検証した。Node.jsなしの環境でLinux WebKitGTKとWindows WebView2を各2回起動し、関連帳票の表示、端末に戻って入力、実ワイヤ、ログアウト時の消去と両回線の解放を確認した。

Windowsではプレビューを開いたまま同じ合成利用者に別のCookieを発行した。プレビュー・取得先が消えて端末表示と入力フォーカスが残り、元のCookieに戻して帳票を開いてからログアウトすると両回線が終わった。

実WebView 4件合格、失敗0件。サーバーとネイティブプロトコルに差分はなく、第3回の回帰結果を参照する。

### 第4回の起動確認（smoke）

```text
$ LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 aidev smoke
smoke: 20261120-native-printer-association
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
Ran 34 tests in 1.639s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/hostserver_database_probe --self-check
{"network":false,"ok":true,"scenario":"self_check","scenarios":["read_only","lob","transaction","cancel"],"version":1}$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_hostserver_database_live.py
...........
----------------------------------------------------------------------
Ran 11 tests in 0.057s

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
Ran 7 tests in 0.281s

OK
$ /usr/bin/env PATH=/no-node-runtime target/debug/examples/vt_session_probe --self-check
{"local_close":true,"ok":true,"ordered_reply":true,"replay":true,"scenario":"self_check","tcp":true,"trace":true,"user_input":true}
$ /usr/bin/env PATH=/no-node-runtime /usr/bin/python3 -I scripts/tests/test_vt_probe.py target/debug/examples/vt_session_probe
.....
----------------------------------------------------------------------
Ran 5 tests in 0.524s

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
