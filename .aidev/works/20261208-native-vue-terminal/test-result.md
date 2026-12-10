# テスト結果: 元Vueからnative端末を使う

対象HEAD: `c6e335e` + `draft.rs` fmt / `display_session.rs` `FieldDraft.either_active` 整合修正

## 実行したもの
- `cargo fmt --all -- --check` — pass (exit 0)
- `cargo test -j 2 -q -p ts5250-tn5250 --features client --lib --test display_session --offline --locked` — 407 unit + 25 loopback passed / 0 failed / 0 skipped
- `cargo test -j 2 -q -p ts5250-server --lib --offline --locked terminal::` — 9 passed / 0 failed / 0 skipped
- `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/*.test.ts` (9 files) — 37 passed / 0 failed / 0 skipped (1053 expect)
- `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts` — pass (exit 0, 公式Volar事前変換 vue-tsc + Vite 278 modules)
- `python3 scripts/native-vue-client-smoke.py --server target/debug/ts5250-server --bun /tmp/rs5250-vue-research/bun-linux-x64/bun` — pass (exit 0, 実HTTP/合成TCP・NodeなしPATH)
- `python3 scripts/terminal-webview-smoke.py --binary target/debug/ts5250-desktop --web-root ui/dist --account-server target/debug/ts5250-server --vue --xvfb /tmp/rs5250-native-xvfb/root/usr/bin/Xvfb` — pass (exit 0, Linux WebKitGTK + 専用Xvfb、2役割ログイン・ConfigCard実GUI設定追加・5250接続・単一AID/非表示保持・12→Field Exit→000012・切断・ログアウト)
- `python3 scripts/migration-progress.py --check` — pass (`OK 66.7% / full 50.0%`、本workでは進捗加点なし・経路変更なし)
- `python3 -I scripts/tests/test_migration_progress.py` — 12 passed / 0 failed / 0 skipped

## 受け入れ基準ごとの判定
- AC1: pass — `ui/test/native-provenance.test.ts` で固定HEAD (`c4b69ea4dd84aedf6a016b81a8656806d6867157`) の全160+ファイルのsha256・`styles.css`/フォント無改変・Nodeなしbundleを確認し、Linux WebKitGTKで `ui/dist` を実配信・操作
- AC2: pass — `native-vue-client-smoke.py` と `terminal-webview-smoke.py --vue` で保存5250接続・入力・応答・切断・失効を確認。古い版 (409 `STALE_DISPLAY`)・grant・権限境界の負例を単体・結合テストで確認
- AC3: pass — `draft` 14 unit + `native-draft.test.ts` 4 + `native-screen.test.ts` 4 + `terminal-webview-smoke.py --vue` で通常SBCS・非表示原値保持・Field Exit二重整形防止・満杯直後終了・DBCS O/E/J/G・継続欄・Unicode・wordwrap・Reset/SysReq/GUI選択の契約を確認
- AC4: pass (Linux/資産レベル、外観ピクセル比較・Windowsは未検証へ明記) — 元 `styles.css`・IBM Plex Mono フォント・元コンポーネント群を直接再利用し、`ui/dist` で元DOM/画面枠・テーマ・タブ導線が動作することを確認
- AC5: pass (Linux範囲、Windowsは未検証へ明記) — NodeなしPATHで公式Vue型検査/Viteビルド・Rust単独HTTP・Linux Tauri起動/終了、`aidev smoke` 19本、進捗非加点・通常配信先 `web/` 維持を確認
- AC-I1: pass — 実WebViewで2役割のLauncher/タブ開閉とログアウト後の本文・回線閉鎖（TCP EOF）を観測
- AC-I2: pass — 単一AID確定・409 `STALE_DISPLAY` での非再送/生存維持・結果不明時の切断非再送をテストで確認
- AC-I3: pass — 実WebViewでtrusted XTest入力による設定追加→接続選択→入力/Field Exit→タブ閉鎖を検証
- AC-I4: pass — 実WebViewで認証切替・接続・閉鎖・アカウントpopover閉鎖のフォーカス経路を確認
- AC-I5: pass — 元ScreenGrid/EmulatorPaneのメニュー・矩形選択・ホイール境界を改変せず再利用

## 失敗の証跡
このラウンドでは最終候補で失敗が発生していない（初回 `cargo fmt --check` の2箇所フォーマット差分と `crates/tn5250/tests/display_session.rs:1363` の `FieldDraft.either_active` 欠落は修正して全通過）。

## 起動確認（smoke）
共有 WSLg で `scs-html-native.py` の focus が維持できないため、AGENTS.md に従い専用 Xvfb（`DISPLAY=:98`, 1600x1000x24）で `aidev smoke` 全19本を実行し exit 0 を確認した。

```
$ DISPLAY=:98 aidev smoke
smoke: 20261208-native-vue-terminal
$ python3 scripts/migration-progress.py --check
OK 66.7% / full 50.0%
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true, "settings_opened": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true, "settings_opened": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true, "settings_opened": false}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true, "settings_opened": false}
... (全19本通過) ...
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 19 本)
```

## 未検証の穴（skip / 環境不足）
- Windows（MSVC / WebView2）での `ui/build.ts`（`typecheck.ts` 含む）・`terminal-webview-smoke.py --vue` 実行は本Linux環境では未検証
- 実 IBM i ホスト対向・OS IME 実打鍵・元Vueと新Vueのピクセル外観比較は未検証
- プリンター・TN3270・VT・ホストサービス（SQL/IFS/Spool/Command/Program/PCML/Dtaq/Message）・監視・マクロのVue結線は未実装（明示抑止・拒否）
- 上記未検証のため、通常配信先 `web/` は切り替えず、受入進捗（`docs/migration/progress.json`）への経路変更・加点は行っていない
