# テスト結果: native画面モデル・参照・静的文字規則

## 実行したもの
T6とtestは同じ67587f9の製品差分を対象とする。T6で収集した最終実行と生smokeを本testゲートの証跡として照合し、製品変更のない反復実行で本数を増やさない
- `cargo fmt --all --check`、`cargo build --workspace --locked --offline -j 2`、SCS/TN5250の `cargo build -p <crate> --examples --locked --offline -j 2`、`cargo clippy --workspace --all-targets --locked --offline -j 2 -- -D warnings` — Linux/Windows両方成功
- `cargo test --workspace --all-targets --locked --offline -j 2` — Linux159 passed / Windows158 passed、各0 failed / 0 ignored。差1は既存Unix専用symlink試験。合格集計317はこの両OSのCargo実行だけとし、以下の再実行/GUI/数値件数を混ぜない
- 同じCargoの `--no-run --message-format=json` から各OS32 test executableを抽出し、PATHからNodeを除外して直接起動 — Linux159 / Windows158再成功。別実行として保持し317へ重複加算しない
- TN5250だけのall-targetsは各101。新screenのintegration33件＋内部raw保持1件を含む。taskごとの反復試験はtask-results.mdを参照
- root Linux driver `/tmp/ts5250-wire-final-linux-check.py`、Windows driver `/tmp/ts5250-wire-final-windows-check.py screen-final`、compiled Linux `/tmp/ts5250-wire-final-compiled.py`。scratchは製品/通常手順の依存にしない

## 受け入れ基準ごとの判定
- AC1: pass — checked Geometry/FieldSpec/typed cell/owned Screenとnative直接試験。旧JS型/JSONreader/移行入口無し
- AC2: pass（明示範囲）— rootがACS原典を開き、32属性/全65536FFW11predicate/270length/FT参照/char分類/byte検算を複数JVMで観測。通常試験はnumericだけを使用。hidden色3値はACSの情報損失として保持する例外。当時の匿名接続直後bufferは24×80/欄bounds/1920座標のmetadataのみでGDS受信未確認。host表示到達の証拠から除外（後続native-display-datastream D2）
- AC3: pass — 6layoutの23040方向比較＋SO4種の15360比較、独立進行状態20ケース、保存検索48ケースとnative補助文字/overlap/Two/跨行/秘匿/CS/range試験。拒否layout2種は全位置比較実績へ含めない。FT参照と完全PS keyboard dispatcherを分ける
- AC4: pass（静的範囲）— 各分類63488 valid BMP scalar、counts2812/375/371、signed66 scalar＋型外surrogate6明示、gates3、実host byte1410。FFW/符号/DBCS/Unicode/CCSID/physical幅を検査し暗黙変換無し。未知CCSID/置換/失敗は固定分類
- AC5: pass — overlapping hidden欄/Two両側closureをsnapshot/text/searchの共通walkerで適用。Debug/失敗は本文/raw/queryを出さない。checked算術、全確保前のinput/output費用、query/prefix/ring/Matches/emit Work、失敗後再成功とimmutable sourceを試験。重要guardの検出力はtask-resultsの変異記録を参照
- AC6: pass — 両OS全体/compiled Nodeなし、Linux専用Xvfbの起動5＋SCS4ケース85操作、Windows WebView2の起動5＋SCS4ケース85操作＋helper2を確認。公開手順と後続DS/editing/READ/Session等の引継ぎを作成

## 失敗の証跡
この統合検証ラウンドでは失敗が発生していない。研究scratchのsetup訂正と作者の初期自作期待の訂正はresearch/measurement-evidence/task-resultsに記録し、最終統合試験と混同しない

## 起動確認（smoke）
専用userspace Xvfbを利用。system installは行わず、trusted/focus/ownership guardを変更しない。Linux終了後にWindowsを直列実行。Linuxの非加速/既存WebKit deprecated警告を含む生出力:

```text
smoke: 20261115-native-screen-model
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
libEGL warning: DRI3 error: Could not get DRI3 device
libEGL warning: Ensure your X server supports DRI3 to get accelerated rendering
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 2 本)
```

Windows（Windows用workspace build済み成果物、WebView2、Nodeなし）の生出力:

```text
{"windows_smoke_helpers":true,"array_shapes":true,"origin_rejection":true,"argument_quoting":true}
{"scenario":"standalone","stop":"forced","native_windows":true,"no_node_path":true}
{"scenario":"native-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"window-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"early-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"missing-assets","stop":"normal","native_windows":true,"no_node_path":true}
{"scs_windows_helpers":true,"invalid_shapes":true,"owned_endpoints":true,"bounded_cdp":true,"child_environment":true,"early_cleanup":true,"initial_input_guards":true}
{"engine":"native-webview2","kind":"main","steps":28,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}
{"engine":"native-webview2","kind":"raw-paint","steps":22,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}
{"engine":"native-webview2","kind":"width-mismatch","steps":13,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}
{"engine":"native-webview2","kind":"reading-width","steps":22,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}

```

## 未検証の穴（skip / 環境不足）
- 新screenを使う完全datastream/PS editing/READ/Session/socket/認証/trace/PrinterSession、新端末UIは今回対象外。静的合格を実キー配置やホスト送信の成功と扱わない
- UnicodeField.max_return_bytesはmetadataであり、欄全体の返却長は後続editing/READで検査する（D9）
- 当時は接続直後のACS buffer metadataのみを観測し、host GDS受信は未確認。signon/menu/実入力をこのworkの証明へ足さない。OS IME、実印刷/PDF、OS clipboard、長時間運転、macOS実機は未検証
- 今回新CLI/HTTP/GUI入口を追加しないpure library workのためsmokeCommandsは増やさず、既存製品基盤/SCS回帰を検査する
