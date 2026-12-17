# テスト結果: 20261217-native-vue-unification

- 対象ブランチ: `feature/native-vue-unification`
- 対象 HEAD: `b43dbea`（`web/` 削除および `#foundation` probe 整理後）

## 受け入れ基準（AC）検証結果

| AC | 判定 | 主な検証コマンド・根拠 |
|---|---|---|
| AC1 | PASS | `web/` 配下 7 ファイルおよび `crates/desktop/src/main.rs` の `#foundation` 分岐・`scripts/terminal-webview-smoke.py` の非 Vue 分岐を削除。`crates/`, `scripts/`, `README.md`, `ui/README.md`, `docs/reference/` に `web/` 既定値・`id="foundation"` 参照が 0 件であることを `grep` で確認。`cargo test -p ts5250-server --test server built_vue_shaped_static_assets_are_served_with_healthz --offline --locked` PASS。 |
| AC2 | PASS | Node 無し PATH で `/tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts`（285 modules, `ui/dist` 生成）および `bun test ui/test/`（`57 pass / 0 fail / 1172 expect`, `native-provenance.test.ts` 含む）PASS。Linux `env -u WAYLAND_DISPLAY DISPLAY=:98 GDK_BACKEND=x11 aidev smoke` PASS (`19 本`, `native-smoke.py` 5 シナリオ `vue-ready`)。Windows `scripts\windows-smoke-checks.ps1` + `scripts\windows-smoke.ps1 -BinaryRoot "$env:TEMP\rs5250-win-target\debug"` PASS (`5/5` シナリオ `vue-ready`, `no_node_path: true`)。 |
| AC3 | PASS | `research.md` §3・§4 の操作一覧に基づき、既存 Vue の 3 ギャップ（関連プリンター `GET /api/terminals/{handle}/printer`・失敗通知・切替、`ScreenGrid.vue` 拡張スクロールバー/ポインター、`PrinterPane.vue` EOJ 確認 `<dialog>`・印刷後フォーカス復帰・プレビュー再読込・状態表示）と保存 5250 `enhanced` 設定を結線。`web/` 削除後に Linux WebKitGTK 4.1 (`scripts/vue-webview-smoke.py` 9/9 + `scripts/terminal-webview-smoke.py` 11/11 + `scripts/native-lifecycle-linux.py` + `scripts/native-resource-benchmark-linux.py`) および Windows WebView2/Edge CDP (`scripts\vue-webview-smoke.py` 9/9) 全通過。 |
| AC4 | PASS | `docs/migration/snapshots/before-20261217-vue-unification.json` を保存のうえ `docs/migration/progress.json` 内の `web/` 依存 20 経路を Vue 証跡へ差替え。`python3 scripts/migration-progress.py --check` (`OK 96.9% / full 78.6%`, 受入取消 0 件) および `python3 -I scripts/tests/test_migration_progress.py` (`12 tests OK`)、`progress.json` / `progress.md` の `web/` 参照 0 件を確認。 |
| AC5 | PASS | `web/` 削除後の状態で Linux/Windows ビルド、Node 無し Bun ビルド、`aidev smoke` (19 本)、Linux/Windows 実 WebView E2E 試験がすべて通過。 |

## 未検証・対象外範囲
- 実 IBM i ホスト対向（専用 DSM 拡張画面・専用プリンター: `T10.live-host-*` は未検証のまま維持）
- macOS（別 work・CI 実行方針のユーザー確認待ち）
- 元 Vue と新 Vue の画素単位スクリーンショット自動比較（元 `styles.css`・`.woff2` の SHA-256 バイト一致は `native-provenance.test.ts` で検証済み）
- 秘密・実機識別子は記録していない。
