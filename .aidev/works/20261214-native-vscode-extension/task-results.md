# Task Results: 20261214-native-vscode-extension

## T1 完了記録
- 対象 HEAD 基盤: `8f94ee4`（branch `feature/native-vscode-extension`）
- 新規作成資産（`vscode-extension/`）:
  - `package.json`, `tsconfig.json`: native Custom Editor `rs5250.editor`（`.rs5250emu`, `.rs5250prt`, `.rs5250spl`, `.rs5250sql`, `.rs5250ifs`）。`nodePath` や Node.js サーバー同梱を持たない。
  - `src/schema.ts`: native v1 文書スキーマ検証・シリアライズ（旧 `.ts5250*` 拒否）。
  - `src/secretCrypto.ts`: VS Code `SecretStorage` 鍵による AES-256-GCM 暗号化・復号・改ざん検出。
  - `src/serviceManager.ts`: native `ts5250-server` 直接起動（`--state-dir` を `0700` 所有者限定で作成）、ロックファイル複数ウィンドウ調停・ハートビート・最終 release 時の graceful 終了（SIGINT → exit 0）。
  - `src/nativeClient.ts`: loopback `Origin` 境界・`/healthz`・Vue `ui/dist` 取得・`/api/access`・`/api/settings`（保存・楽観的競合 409）・`/api/terminal` の型付きクライアント。
  - `src/webviewHtml.ts`: 厳格 CSP / nonce / HTML エスケープ付きで既存ビルド済み Vue UI（`ui/dist`）を埋め込む Webview HTML 生成。
  - `src/rs5250EditorProvider.ts`, `src/extension.ts`, `src/vscode.d.ts`: 参照カウント管理（acquire 失敗ロールバック・対応なし release 無視）と Custom Editor プロバイダ。
  - `test/unit.test.ts`, `test/native-integration.test.ts`: 単体試験 6 件＋実コンパイル済み `target/debug/ts5250-server --web-root ui/dist`（`PATH=/no-node-runtime`）結合試験 1 件。
- 検証結果:
  - `bun test`: 7 pass / 0 fail（48 expect() calls, 242ms）
  - `bun build src/extension.ts --target=node --external=vscode`: 6 modules bundled (16.32 KB, exit 0)
  - `DISPLAY=:98 aidev smoke`: pass (19/19)
- 受入経路影響: `T13.vscode` および依存先 `T8.native-contracts`（全提供形態 HTTP / WS / MCP / CLI / VS Code / HLLAPI の native 契約結合検証が揃う。独立最終レビュー通過後に `accepted` へ更新）
