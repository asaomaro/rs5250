# テスト結果: native program親統合

## R1（親初回の記録、T7へ差戻し済み）

### 実行したもの

統合test進行中。最終判定・件数は全検証後に記す。子05正式review完了・親T1〜T5完了、code HEAD f2fa6f4で開始した。

## 失敗の証跡

### 初回live実行のprovider指定不足

最初はharness既定VERIFYを使ったが、既存の明示env providerはPUB400 prefixだった。秘密ファイルは読まず、9候補キーの存在boolだけをプロセス内で確認し、公開オプション`--env-prefix PUB400`を付け直した。製品へのfallback/互換loader追加は行わない。初回はexit2の通信前拒否で、実機認証失敗ではない。

```sh
$ /home/asaomaro/.local/bin/uv run --no-project --offline --env-file .env.pub400-verification.local /usr/bin/python3 -I scripts/hostserver-program-live.py --binary target/debug/examples/hostserver_program_probe --scenario read_only --security plaintext --repeat 2 --deadline-ms 60000
{"version":1,"error":"invalid_configuration"}
```

stdoutは実行時`/tmp/ts5250-host-program-parent-linux-readonly.json`へredirectし、そのまま上記へ転記した。修正後のrunは別に判定する。

## 受け入れ基準ごとの判定

進行中。親ACはまだ完了へ変更しない。

## 起動確認（smoke）

親最終回帰で実施する。

## 未検証の穴（skip / 環境不足）

integration-checklist参照。親最終検証は進行中である。

### Linux実機readonly: 型付きCL構築拒否

```sh
$ /home/asaomaro/.local/bin/uv run --no-project --offline --env-file .env.pub400-verification.local /usr/bin/python3 -I scripts/hostserver-program-live.py --binary target/debug/examples/hostserver_program_probe --scenario read_only --security plaintext --env-prefix PUB400 --repeat 2 --deadline-ms 60000
{"version":1,"kind":"native_program_verification","scenario":"read_only","platform":"linux","requested_runs":2,"completed_runs":1,"ok":false,"runs":[{"ok":false,"status":"probe_failed","exit_code":1,"child_stopped":true,"outcome":"reported","receipt":{"close":{"attempted":true,"failure":null,"ok":true},"comparisons":{"getters_equal":true,"job_equal":true},"failure":null,"ok":false,"scenario":"read_only","steps":[{"api_available":0,"api_provided":8,"cached":false,"delivery":"reply_received","disposition":"ready","errno":null,"failure":null,"ok":true,"step":"job_before","typed":"ok","wire_return_code":0},{"api_available":null,"api_provided":null,"cached":false,"delivery":"reply_received","disposition":"ready","errno":null,"failure":null,"ok":true,"step":"existence","typed":"ok","wire_return_code":0},{"api_available":0,"api_provided":8,"cached":false,"delivery":"reply_received","disposition":"ready","errno":null,"failure":null,"ok":true,"step":"job_after","typed":"ok","wire_return_code":0},{"api_available":0,"api_provided":8,"cached":false,"delivery":"reply_received","disposition":"ready","errno":null,"failure":null,"ok":true,"step":"pcml_job","typed":"ok","wire_return_code":0},{"api_available":0,"api_provided":0,"cached":false,"delivery":"reply_received","disposition":"ready","errno":0,"failure":null,"ok":true,"step":"service_first","typed":"ok","wire_return_code":0},{"api_available":0,"api_provided":0,"cached":false,"delivery":"reply_received","disposition":"ready","errno":0,"failure":null,"ok":true,"step":"service_second","typed":"ok","wire_return_code":0},{"api_available":0,"api_provided":0,"cached":false,"delivery":"reply_received","disposition":"ready","errno":0,"failure":null,"ok":true,"step":"pcml_first","typed":"ok","wire_return_code":0},{"api_available":0,"api_provided":0,"cached":false,"delivery":"reply_received","disposition":"ready","errno":0,"failure":null,"ok":true,"step":"pcml_second","typed":"ok","wire_return_code":0},{"api_available":null,"api_provided":null,"cached":false,"delivery":"reply_received","disposition":"ready","errno":null,"failure":null,"ok":true,"step":"definition","typed":"ok","wire_return_code":0},{"api_available":null,"api_provided":null,"cached":false,"delivery":"not_sent","disposition":"ready","errno":null,"failure":null,"ok":false,"step":"defined_command","typed":"interpretation_rejected","wire_return_code":null}],"version":1}}]}
```

exit1、completed_runs1。前9step成功、defined_commandはnot_sent/Ready/interpretation_rejected、close成功。次fresh runは開始していない。実機成功に読み替えず、原因特定後に該当子codingへ戻す。rawや実識別子はreceiptに含まない。

## R2（39287e0、統合検証進行中）

現在はWindows GUIのみ環境確認待ちで、test承認/親AC完了/deliverは行っていない。通常試験のgreenでGUIをpass/skipへ置換しない。

| 構成 | Linux passed/failed/ignored | Windows passed/failed/ignored |
|---|---:|---:|
| workspace default all-targets | 743/0/0 | 742/0/0 |
| workspace client feature all-targets | 890/0/0 | 889/0/0 |
| 上記clientと同じ90 compiled成果物、Node無しPATH | 890/0/0 | 889/0/0 |
| hostserver no-default-features all-targets | 305/0/0 | 305/0/0 |

各OSのfmt、workspace default/client build/clippy(-D warnings)、SCS/TN5250/hostserver examples事前buildも成功。default/pure/replay/OS反復をunique試験へ合算しない。Python21/21は不変sourceの子05T7証拠を採用。Linux/Windowsの1件差は既存platform条件を含む構成差で、ignoredへ丸めない。

Source fresh full readonly/own-QTEMP各2、native Linux/Windows readonly/queue各2をverification/integration-live.jsonに記録した。native readonlyは同sourceのT7確認を採用した。queueは本文3/10/40、選択/action/wait、作成とpost/pre-cleanup job、削除/不在/local closeを確認。Source/nativeやfresh間の実job/getter値を一致要求せず、raw/host識別子/本文/digestはRAMだけ。typed CLの構築/送信/既知CPD0031拒否/再利用は確認し、業務成功は未確認を維持する。

### 失敗の証跡（R2）

このラウンドの通常回帰/実機で製品の失敗は発生していない。Windows GUIのpreflightはinput desktop=screen_saverで、通常threadのSendInputは0、thread割当てはERROR_BUSY170、専用threadへの割当て成功後もSendInputは0/ERROR_ACCESS_DENIED5だった。verification/windows-desktop-unavailable.jsonを参照する。ACL/lock policy変更・Windows資格情報入力・global process killは行っていない。利用者へ解除を非同期依頼し、他の検証を継続する。

### 起動確認（smoke）

親最終workspace成果物で、専用Xvfb X11/software renderingの5本smokeがpass。HTTP/Tauri/SCS・PCML・program self-check・Python21の入口を確認した。自身のXvfbだけを終了し、実ホスト/UI業務結線やWindows GUIへ広げない。

```text
smoke: 20261116-native-hostserver-program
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
Ran 21 tests in 1.587s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
```

両OSのNode/npm/npxがPATHから見えない環境と空の新targetで、hostserver client examplesのcold buildも成功した。全GUI/workspace cold buildではない。477fileの最終source snapshotと現在のhashは全一致。

### 未検証の穴（skip / 環境不足）

Windows launcher/GUI/SCSはスクリーンセーバー解除後に実施する。typed CL業務成功、実機TLS、OS送信stall、macOS、IME/OS clipboard/実印刷/PDF/長時間は未確認。local close/子停止をremote job終了ackへ、全copy消去やOOM回復等の保証外を確認待ちpass項目へ置換しない。


## Windowsの通常デスクトップでの再開（2026-11-18）

入力desktopは `default`。Windowsビルド済み成果物を使い、`scripts/windows-smoke.ps1` と `scripts/scs-html-native.ps1` を順に実行した。対象アプリとSCSの依存ソースは、成果物をビルドした `4750a41` と実行時の `cafdb0c` で同一。後者の製品差分はhostserverの属性交換のみ。

```text
{"scenario":"standalone","stop":"forced","native_windows":true,"no_node_path":true}
{"scenario":"native-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"window-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"early-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"missing-assets","stop":"normal","native_windows":true,"no_node_path":true}
{"stage":"reading-width-focus","reason":"native_input_intervened","event":"scs-native-failed"}
```

launcherの起動と終了は5ケースで成功した。SCSの全体はexit 1。SCSだけを別プロセスで直列に1回再実行した。

```text
{"stage":"raw-paint-verify-19","reason":"document_focus","event":"scs-native-failed"}
```

再試行もexit 1。初回の入力時刻変化の発生元は未確認で、再試行では文書フォーカスが成立しなかった。途中まで進んだSCSケースを全体合格へ数えず、親の正式test承認は保留する。OS印刷やIMEの判定はこの検証の範囲外。
