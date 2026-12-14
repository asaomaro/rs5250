# Design: 20261214-native-vscode-extension

## 1. モジュール構成（`vscode-extension/`）
- `package.json` / `tsconfig.json`: Custom Editor `rs5250.editor`（`.rs5250emu`, `.rs5250prt`, `.rs5250spl`, `.rs5250sql`, `.rs5250ifs`）。設定項目は `rs5250.serverBinaryPath`（任意の上書き）のみ。`nodePath` や Node.js 同梱設定は持たない（AC1）。
- `src/schema.ts`: 新規 native 文書スキーマ（`version: 1`, `kind`: `display|printer|spool|sql|ifs`, `host`, `port`, `tls`, `protocol`, `deviceName`, `ccsid`, `systemId`, `sessionId`, `encryptedPassword`）の厳格検証とシリアライズ（AC1, AC3）。
- `src/secretCrypto.ts`: VS Code `SecretStorage` 由来の 32 バイト鍵による AES-256-GCM 暗号化・復号・改ざん検出（AC3）。
- `src/serviceManager.ts`: native `ts5250-server` バイナリーを直接 `spawn` し、stderr の `listen http://127.0.0.1:<port>` 行からポートを取得、`service.json` ロックファイルによる複数ウィンドウ調停・ハートビート・古いロック回収・最終 release 時の graceful 終了（SIGINT/SIGTERM）を行う（AC2）。
- `src/nativeClient.ts`: loopback `ts5250-server` への型付き HTTP クライアント（`Origin: http://127.0.0.1:<port>` 付与、`healthz`, `getAccess`, `getSettings`, `putSettings`, `listTerminals`, `startTerminal`, `getTerminal`, `deleteTerminal`）。秘密・資格情報をエラー文字列に含めない（AC3）。
- `src/webviewHtml.ts`: 厳格な CSP（`frame-src http://127.0.0.1:<port>`, `script-src 'nonce-...'`）で既存 Vue UI（`ui/dist`）を埋め込む Webview HTML を生成し、HTML/属性エスケープを強制する（AC1, AC3）。
- `src/rs5250EditorProvider.ts` / `src/extension.ts`: Custom Editor プロバイダとウィンドウ単位参照カウント（`acquire` 失敗時のロールバック、対応なし `release` 無視）、パネル開閉と文書保存（AC1, AC2, AC3）。

## 2. 結合検証（`vscode-extension/test/`）
- `vscode-extension/test/unit.test.ts`: `schema.ts`, `secretCrypto.ts`, `webviewHtml.ts`, 参照カウント/失敗ロールバックの単体・異常系試験（AC1, AC3）。
- `vscode-extension/test/native-integration.test.ts`: 実コンパイル済み `target/debug/ts5250-server --web-root ui/dist` を `PATH=/no-node-runtime` で `ServiceManager` から起動し、`/healthz`・Vue `ui/dist` 配信・`/api/access`・`/api/settings` 保存/楽観的競合 409・不正 Origin 403・ローカル合成 TN5250 対向への端末接続/取得/切断・`ServiceManager.release()` 正常終了（exit 0）を一貫検証する（AC2, AC3, AC4）。
