# Requirements: VS Code 拡張（native `ts5250-server` + 既存 Vue `ui/dist` 結線、`T13.vscode`）

## 目的
移行進捗 `T13.vscode`（「VS Codeからnative端末・ホスト操作する」）を、新規利用者向けの native 契約として `vscode-extension/` に実装・検証し受け入れる。旧 Node.js サーバーや Node.js ランタイム同梱は一切行わず、製品実行時はコンパイル済み Rust バイナリー `ts5250-server` と既存ビルド済み Vue UI（`ui/dist`）を直接起動・結線する。

## スコープ
- 対象: `vscode-extension/` 配下の Custom Editor 拡張（`.rs5250emu`, `.rs5250prt`, `.rs5250spl`, `.rs5250sql`, `.rs5250ifs`）。
- 起動するバックエンドは native Rust バイナリー `ts5250-server --web-root <ui/dist> --port 0 --state-dir <dir>` のみ（`PATH=/no-node-runtime` で動作し、Node.js サーバーやランタイム同梱を持たない）。
- Webview は既存のビルド済み Vue UI（`ui/dist`）を厳格な CSP / nonce / origin 境界のもとでホストする（画面や端末編集規則を再発明しない）。
- 状態管理: ロックファイル調停・ウィンドウ単位参照カウント・ハートビート・異常終了/ビルドID変更時の再起動・全パネル閉鎖時の graceful 終了（`ServiceManager`）。
- 秘密管理: VS Code `SecretStorage` 由来の AES-256-GCM 鍵で接続パスワードを保護し、ログ・Webview HTML へ秘密を出さない（`ExtensionSecretCrypto`）。
- native HTTP 契約連携: `ts5250-server` の `/healthz`, `/api/access`, `/api/settings`（保存・楽観的同時実行競合検出）, `/api/terminals`（接続・画面取得・切断）, 不正 Origin 拒否を結合検証する（`NativeServerClient`）。
- スコープ外: 旧 `.ts5250*` 設定形式の自動移行・互換層、VS Code Marketplace への公開、macOS 実機検証。

## 受け入れ基準（AC）
- [x] AC1: `vscode-extension/` が新規ネイティブ契約（`package.json`, `schema.ts`, `secretCrypto.ts`, `serviceManager.ts`, `nativeClient.ts`, `webviewHtml.ts`, `rs5250EditorProvider.ts`, `extension.ts`）として型検査（`bun` / `tsc`）を通り、Node.js サーバー・旧 `.ts5250*` 互換層を持たないこと。
- [x] AC2: `ServiceManager` が Node 無し環境（`PATH=/no-node-runtime`）で実コンパイル済み `target/debug/ts5250-server --web-root ui/dist` を起動・調停・参照カウント管理し、最終 release で正常終了（exit 0）まで完了すること。
- [x] AC3: `NativeServerClient` および実 `ts5250-server` の結合試験で、`/healthz`・Vue `ui/dist` 配信・`/api/access`・`/api/settings` 保存と楽観的競合拒否（409）・不正 Origin 拒否（403）・合成 TN5250 ホストへの端末セッション作成/取得/切断、および `schema.ts` / `secretCrypto.ts` / `webviewHtml.ts` / `extension.ts` 異常系・取消・秘密保護をすべて検証すること。
- [x] AC4: `DISPLAY=:98 aidev smoke`（19 本）および `migration-progress.py --check` / `test_migration_progress.py` が通り、独立最終レビューで `APPROVED` を得ること。
