# テスト結果: Program余剰返信peer

## 実行したもの

product/test snapshot `2c21a62`。本workの差分はtest helper一つで、製品srcは変更していない。

- Linux hostserver default全target: 372 passed / 0 failed / 0 ignored、client全target: 522 / 0 / 0、doc24 / 0 / 0。client examplesとclippy -D warnings、fmt、workspace build、SCS examples成功（verification/formal-linux.json）
- Linux対象 `cargo test -p ts5250-hostserver --features client --test program_probe --offline --locked`: 24 / 0 / 0。compiled同binaryをNode/npm/npx無しPATHで直接実行し24 / 0 / 0（verification/task-linux.json）
- Windows MSVC対象もclient examples→Program契約24 / 0 / 0→clippy全targets→compiled Node無し同binary24 / 0 / 0。Source固定後のtask結果を正式testでも再用し、不必要に同じ24件を重ねて数えない（verification/task-windows.json）
- 8意味変異はcompile後runtime失敗、byte完全復元後に再検証（verification/mutations.json）。完全要求強制、frame完了即成功、相関無検査、長さ上限緩和、read上限逸脱、reset拒否、deadline呼出欠落、残時間0許可の各反例を検出した
- 代表passedメトリクスはLinux client522＋別Python合成21=543。default/他OS/Node無し/doc/変異/smoke caseは重複加算せず、この値を新規・unique test定義数と呼ばない

## 受け入れ基準ごとの判定

- AC1: pass — literal27byteの全prefix0..27をchunk1/3/1024、EOF/reset/abort/broken pipeで受理した。actual TCP Extra枝も同observerを使う
- AC2: pass — 可観測ID/相関の各byte破壊、length0/19/16385/u32MAX、宣言全長＋1byte、timeout/WouldBlock/Interrupted/UnexpectedEofを拒否。最大16384と27の境界でread総量は宣言+1以下。合成clockで期限到達/超過、fragment途中/閉鎖直前の期限を検査した
- AC3: pass — 両OS通常/Node無しのactual compiled Program main契約が成功。correlation_mismatch/PossiblySent/close非試行とsignon/service no_second_acceptを保持し、通常peerの完全request要求を変更していない

## 失敗の証跡

正式testラウンドでは失敗が発生していない。coding初稿Windowsは通常24成功後にitems_after_test_moduleでlint失敗し、module末尾移動後に通過した（D3、verification/task-initial-windows.json）。発端のT2 Windows ConnectionResetは別workの失敗で、T2差分と共にstashへ保存してある。本workの成功でT2を完了にしない。

## 起動確認（smoke）

private Xvfb X11を所有して実行し、終了後terminate/waitした。workspace/SCS examplesとclient examplesを事前build済み。新しい製品入口を足していないためsmokeCommandsの追加は不要。

```text
smoke: 20261117-program-extra-reply-peer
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
Ran 21 tests in 1.838s

OK
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())

```

## 未検証の穴（skip / 環境不足）

定義した合成/compiled契約のignore/skipは0。実ホストやWindows GUI、native SQL、全Windows workspace起動を当workの合格へ広げない。Windows全hostserver matrix/Node無しはT2復元後に改めて確認し、Program親のWindows GUI保留は継続する。人間のPRレビューは未実施、リモートpush/PRは全移行の最後まで行わない。
