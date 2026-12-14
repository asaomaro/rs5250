# Review: 20261214-native-vscode-extension

## 1. 初回独立最終レビュー（`6d20e536-a42f-4ca1-9f25-d8f4a615d6b5`）
- 判定: `CHANGES_REQUESTED`
- MUST 1 件: `nativeClient.ts` の `/api/terminal` 契約（`Connect` フィールド・`x-ts5250-connection` ヘッダー）を実 `crates/server/src/terminal/mod.rs` に整合させ、ローカル合成 TN5250 対向への接続→スナップショット取得→切断→404 の実結合試験を追加すること。
- SHOULD 2 件: `ServiceManager.acquire()` の `buildId` 不一致時における旧プロセス停止、`stateDir` `0700` アサートおよび `resolveNativePaths` 単体試験追加。
- NIT 1 件: 試験実行ランタイム前提の明記。

## 2. 修正後再レビュー（`6d20e536-a42f-4ca1-9f25-d8f4a615d6b5`）
- 判定: **`APPROVED`**
- MUST: 0 件 / SHOULD: 0 件 / NIT: 1 件（`test-result.md` のバンドル数を `7 modules (16.72 KB)` に同期済み）
- 確認事項:
  - `bun test`: 8 pass / 0 fail / 59 expect() calls（実 `ts5250-server` Node 無し PATH・合成 TN5250 接続/取得/切断・`Origin` 403・`/api/settings` 409・`0700` `stateDir`・既存 Vue `ui/dist` 配信・clean exit 0）。
  - `T13.vscode` および全提供形態（HTTP/WebView・MCP・CLI/TUI・HLLAPI・VS Code）の native 公開契約結合検証が揃う `T8.native-contracts` の受入を承認。
