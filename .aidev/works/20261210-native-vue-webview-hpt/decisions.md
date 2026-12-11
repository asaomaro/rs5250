# 判断ログ: 20261210-native-vue-webview-hpt

- **D1（製品コード無改変・probe 最小拡張）**: `web/assets/printer.js` と `crates/server/src/settings/printer.rs` は HPT（`transform_to: "*HP4"`, `ts5250-report-1.prn`, 非プレビュー, 明示 EOJ, 切断時消去）を既に実装済みであったため製品挙動を変更せず、`crates/desktop/src/main.rs` の `--smoke-test` 専用 `printer-ui` probe にのみ `downloadPath` を追加して実ハンドルの切断後認証済み HTTP `404` と DOM `href` 消去を検証した。
- **D2（進捗台帳 `T13.printer-hpt-linux` のみ加点）**: `docs/migration/policy.md` に従い、実装・Linux 実 WebView 2 回連続検証・独立 `cross` 点検（round 2 `FINDINGS: 0`）を先にコミット確定（`e2ad86c`）したうえで前回スナップショットを保存し、`T13.printer-hpt-linux`（重み 1/56）のみ受入済みへ更新した（66.7% → 66.9%）。Windows・実機・自動印刷および通常配信先 `web/` 切替は未検証のまま据え置いた。
