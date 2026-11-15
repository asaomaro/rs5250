# テスト結果: 新規ユーザー向けnative構成

## 実行したもの
最終source c4290ed、T6 ae832f8。実行はT6と本test工程、詳細はtask-results/final-verification.json。コードを変えず合格済み試験をむやみに反復しない。

| 検査 | Linux | Windows |
|---|---|---|
| workspace build / SCS・TN examples build / fmt / clippy -D warnings | exit0 | exit0 |
| cargo test --workspace --all-targets --locked --offline | 125pass/0fail/0ignored | 124pass/0fail/0ignored |
| compiled全test、Node無しPATH | 26本/125pass | 26本/124pass |
| native launcher | 5scenario pass | 5scenario pass |
| SCS native | 4case/85step pass | 4case/85step pass |
| Windows helpers | 対象外 | launcher/SCSの2script pass |

Cargoの件数差1はUnix限定symlink/special file試験。compiledは同じassertionの再実行でありunique追加件数に足さない。metricsのpassed=249はOS別Cargo合計だけで、GUI/vector/child probe件数を混ぜない。Cargo ignored0、今回のscope内skip0。

Linux commands: cargo fmt/build/test/clippyとexamplesはtask-resultsのT6、driver `/tmp/ts5250-wire-final-linux-check.py`。Windowsは `/tmp/ts5250-wire-final-windows-check.py fresh-final`、Windows cacheのtn5250-fresh-final-*.log。compiled実行はCargo --no-run --message-format=jsonのexecutable一覧を使いLinux /no-node-runtime、Windows C:\no-node-runtimeで実行した。

## 受け入れ基準ごとの判定
- AC1: pass — 親AC4/AC7/AC10/T7/T13/T14、AGENTS/README/公開手順と旧decisionsを新規ユーザー方針へ同期。旧screen workを中止、別converter方針を明記
- AC2: pass — baseのnative offset/String/log、charset819/IBM932/943、TN retry/auth/reflection、SCS型/数値/旧glyphとserver旧bootstrapを削除/置換。通常依存からryu-js/encoding_rsを撤去
- AC3: pass — OverGlyph/glyphs/fallback撤去、rawをscalar対応、history/paint/重ね/分数罫線/読み替え維持。native19試験と実WebView各85step、root実関数37/939/1399二runで確認
- AC4: pass — research/charset-evidence/wire-cleanup-evidence/各監査/decisionsに削除境界を記録。ACS事実と旧拡張を区別し、実raw wireや特殊装置名/認証/安全上限は保持
- AC5: pass — 通常旧shape/tag/member全一致をnative直接期待へ置換。数値変換表と独立命令/EOF/wire目標は意味を明示して再利用し、元repo/Nodeを起動しない。両consumerと公開手順を独立点検
- AC6: pass — 上記両OS全体/compiled/native、cross独立点検0。native-screen-handoff.mdで新設計からの継続と未完了を明示

## 失敗の証跡
このtestラウンドでは失敗が発生していない。coding中のGUI/focus/DPR/Clippyの失敗と訂正はtask-results T4/T5へ記録済み。

## 起動確認（smoke）
Linuxはuserspace Xvfb 1600x1000x24専用X11。実行: `env PATH=<userspace-xvfb>/usr/bin:/usr/bin:/bin xvfb-run -a -s '-screen 0 1600x1000x24 -nolisten tcp' aidev smoke`。configの2commandは新規web/defaultと新SCS manifestを既に検査し、新しいCLI入口は追加しないためsmokeCommandsを増やさない。

```
smoke: 20261115-native-fresh-install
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

## 未検証の穴（scope外）
macOS実機、共有WSLgでの安定したfocus、人の日本語IME操作、OS clipboard、実紙/PDF、配布物、長時間運転は未確認。Windows standalone停止はforcedでCtrl+C正常終了を主張しない。Rustの完全screen/datastream/Session/socket/host認証/新規設定store/hostserver/他端末/アプリ結線は親計画の未完了であり、このcleanupの合格で完成にしない。実機や利用者データは変更していない。
