# テスト結果: SCS論理ページ・印字履歴・帳票HTML

## 実行したもの
- 凍結commit `088b08e`、Linux Rust 1.100.0: `cargo fmt --all --check`、`cargo clippy --workspace --all-targets --offline --locked -j 2 -- -D warnings`、`cargo test --workspace --offline --locked -j 2`、`cargo build --workspace --offline --locked -j 2`、`cargo build -p ts5250-scs --examples --offline --locked -j 2` — 全exit0。67 passed / 0 failed / 0 ignored。base13/EBCDIC15/SCS22/desktop1/server16
- Windows x64 MSVC Rust 1.100.0: 専用Cargo/Rustup cache/target、jobs2で同じfmt/clippy/test/workspace build/examples buildをoffline/locked実行 — 全exit0。66 passed / 0 failed / 0 ignored。Unix symlink試験1件はcfg対象外
- Cargo JSONで全workspaceのcompiled test実体14本を取得し、envを `PATH=/no-node-runtime` だけにして直接実行 — 計67 passed。logger child probeも同じ制限で実行。通常試験は原版/ACS/Nodeを起動しない
- 4種のHTML exampleを各2回、NodeなしPATHから生成して全byte一致。引数なし/未知case/余分な引数を拒否し、失敗時にファイルを作らない
- `cargo tree -p ts5250-scs --edges normal --offline --locked` — 直接normal依存はbase/ebcdic/ryu-js=1.0.3。端末・hostserver・Nodeへ依存しない
- 原版のdecoder1653観測中typed1649を実行（original466/EOF1132/その他意図差51、JS-only4は明示除外）。reportは691 typed/38 JS-only、HTMLは45 typed/5 JS-only、primitives32。108出所指紋と採取2回・root別採取の全byte一致はT1で確認済み
- 39修正case/262checksと全1132 EOFの独立目標を再生。EOFのACS観測は別JVM2回が一致、1126正常停止/6 bounds例外。Rustは例外を再現せず確定prefix/SPCCと次jobを確認。raw UTF16/optional/NaN payload・負0、FF/job状態、signed罫線、全履歴/extent、各累積budgetと確保前拒否を確認
- coding中の変異はUTF16分断/scale欠落/算術飽和、制御消費/部分命令適用/EOF・trim・preflight、reportの幅/先頭判定/f64、HTML escape/二重描画/reading/box/extent/budget、native偽key/実倍率/focus/reading、Windows秘密env除去、semantic幅、case省略を対象にassert失敗で検出し復旧。[タスク記録](review.md)参照。T7-1のcase省略は一時wrapperだけを変え、残caseが成功してもcase_coverageでexit1
- 最終実機比較: `node --env-file=<ignored local credentials> <outside-repository read-only probe>` で既存spoolを2回取得。3589bytesが一致し、明示273設定で原版3page/Rust3pageのlegacy全投影と再復号が一致。Rust子のenvはNodeなしPATHのみ。実ACSもremaining0/完了3/描画3/291commands/3147units/保留1。取得/比較はpipeとmemoryだけ、本文・識別子を保存せずホスト資産を作成/削除しない。[匿名数値証拠](live-evidence.json)。スプール自体のCCSIDは独立取得していない
- 両nativeは共有4case/84step（main28/raw-legacy21/raw-paint22/width-mismatch13）、7font候補/初期値/page/SO・SI/reading、実trusted key・click・wheel、focus/identity、paint・旧glyphの位置/倍率/extent/clip、Selection文字列とprint CSS全page/区切りを検証。width caseは1reading、他3caseは2reading。7候補は導入済み7書体の主張ではない
- taskcheck9タスク/指摘1とcross2round/指摘1はcodingで解消。AC11/11、design11/11、tasks11/11、gap0

## 受け入れ基準ごとの判定
- AC1: pass — 全対応command/状態/EOFと異常を保存契約/独立ACS目標で検証し、同期消費だけの書式と未対応を列挙
- AC2: pass — 原版legacy投影と独立paint/罫線/倍率/幅・raw履歴を確認。情報損失の差と安全なEOF処理を判断記録に分離
- AC3: pass — report全公開関数をUTF16/optional/IEEE754 bitsで比較。JS型外の呼出しはFFIへ保留
- AC4: pass — 全typed HTML入力/escape/初期設定/自己完結性と両実WebView描画を確認。実印刷/UI結線とは区別
- AC5: pass — 全compiled試験とexamplesがNodeなしPATHで成功し、純粋依存と既存base/EBCDICを維持
- AC6: pass — 両OS全体試験/build/既存5smokeと新規4case成功。親T9-4/T9はreview/deliver終了まで未チェックで維持し、最終deliverで同期する
- AC-I1: pass — 初期font/SO・SI/reading/page0と新規context、利用者設定を保存しないwrapper所有領域を確認
- AC-I2: pass — theme/reading2値・SO・SI3値・font7候補・pageをnative操作し実styleへ即時反映
- AC-I3: pass — native Tab/Space/矢印のtrusted event、checked/実表示を確認。製品HTMLにscriptはない
- AC-I4: pass — 文書identity/hasFocus/input activeElement/可視outlineを各step確認。開始前activateだけをsetupとして使用
- AC-I5: pass — paint/legacy/blank/raw-only/Unicode幅差を両OSで確認。水平scroll、DOM Selection値とCSS print mediaの全ページ・区切り/復元を確認

## 失敗の証跡
このtestラウンドでは失敗が発生していない。coding中の失敗と意図的変異はreview.md/decisions.mdに記録済みで復旧した。GUIを直列実行し、focusの無いrunを成功へ読み替えていない。

## 起動確認（smoke）
workspaceとexamplesをbuild後に実行。SCSの新規入口をsmokeCommandsの2本目へ追加済み。Linux生出力:

```text
smoke: 20261114-native-scs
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
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-legacy","steps":21,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7}]}
smoke: pass (exit 0, 2 本)
```

Windowsも既存helper/5起動case/SCS helper/4caseを直列実行。生出力:

```text
{"windows_smoke_helpers":true,"array_shapes":true,"origin_rejection":true,"argument_quoting":true}
{"scenario":"standalone","stop":"forced","native_windows":true,"no_node_path":true}
{"scenario":"native-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"window-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"early-close","stop":"normal","native_windows":true,"no_node_path":true}
{"scenario":"missing-assets","stop":"normal","native_windows":true,"no_node_path":true}
{"scs_windows_helpers":true,"invalid_shapes":true,"owned_endpoints":true,"bounded_cdp":true,"child_environment":true,"early_cleanup":true}
{"engine":"native-webview2","kind":"main","steps":28,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}
{"engine":"native-webview2","kind":"raw-legacy","steps":21,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}
{"engine":"native-webview2","kind":"raw-paint","steps":22,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}
{"engine":"native-webview2","kind":"width-mismatch","steps":13,"fontCandidates":7,"ok":true,"trustedInput":true,"documentFocus":true,"noNodePath":true}

```

DRI3/非推奨APIの診断は実表示/操作を妨げず、両commandの終了codeと全guardの成功を確認した。Windows単独serverは強制停止で、Ctrl+C正常終了とはしない。

## 未検証の穴（skip / 環境不足）
- macOS実機なし。全ACS書式/全設定/紙の完全一致、各aliasの有効ACS UI設定、全font導入は未確認
- OS clipboard、IME、OS実印刷/PDFは未検証。DOM Selection/print CSSをこれらの代用としない
- ホストspool自体のCCSIDは未確認。273を明示した比較で、Rustホスト接続/PrinterSession/アプリUI/PDF結線の完了ではない
- 親T7/T10〜T14等の設定/認可/端末/hostserver/MCP/HLLAPI/各frontend/TS外部提供形態/FFIとfrontend build/testのNode排除、最終資源/長時間計測は継続タスク

passed=154はLinux67+Windows66+既存起動10+SCS native case8+Windows helper2+実機比較1。84stepやfixture内各assert、compiled再実行67、変異・再採取・exampleの重複分は加算しない。
