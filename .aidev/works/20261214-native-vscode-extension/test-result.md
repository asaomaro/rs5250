# Test Result: 20261214-native-vscode-extension

## 1. 受入基準（AC1〜AC4）照合
- **AC1 (native 契約実装・バンドル検査・Node サーバー/旧互換排除)**: PASS
  - `vscode-extension/` に `package.json`, `tsconfig.json`, `src/{schema,secretCrypto,serviceManager,nativeClient,webviewHtml,rs5250EditorProvider,extension,vscode.d}.ts` を実装。
  - `bun build src/extension.ts --target=node --external=vscode`: 7 modules bundled (16.72 KB, exit 0)。
  - `package.json`・`schema.ts` に Node.js サーバー起動や旧 `.ts5250*` 互換・自動移行層が無いことを確認（`kindFromFilename("legacy.ts5250emu")` は拒否）。
- **AC2 (`ServiceManager` による Node 無し PATH での実 `ts5250-server` 起動・調停・正常終了)**: PASS
  - `test/native-integration.test.ts` で `PATH=/no-node-runtime` の環境下で実コンパイル済み `target/debug/ts5250-server --web-root ui/dist --port 0 --state-dir <tmp>`（`0700`）を起動。
  - 2 ウィンドウ調停（同一 PID/port 共有、1 ウィンドウ目解放後も稼働継続）、最終 release で `stopped: true, exitCode: 0` を確認。
- **AC3 (実 `ts5250-server` 結合＋単体・異常系・秘密保護検証)**: PASS
  - `bun test`（ランタイム: `/tmp/rs5250-vue-research/bun-linux-x64/bun`）: 8 pass / 0 fail / 59 expect() calls。
  - 実サーバー結合確認: `stateDir` `0700` 権限、`GET /healthz` (`ok`), `GET /`（既存 Vue `ui/dist` `<div id="app">`）, `GET /api/access` (`local`), 不正 `Origin: https://evil.example` → `403`, `GET/PUT /api/settings` 保存＋旧版送信 → `409` 楽観的競合拒否、ローカル合成 TN5250 ホストへの `POST /api/terminal` 接続・`GET /api/terminal` (`x-ts5250-connection`) `"OK"` セル確認・`DELETE /api/terminal` 切断・切断後 `404`、Custom Editor Webview HTML 生成。
  - 単体・異常系: `schema.ts` 未知項目/不正版/不正ポート拒否、`secretCrypto.ts` AES-256-GCM 往復＋改ざん拒否、`webviewHtml.ts` 厳格 CSP＋XSS エスケープ、`createRefCountedService` 起動失敗ロールバック＋未対応 release 無視、`paths.ts` (`resolveNativePaths`) の Development/Production・`overrideBinary`・`linux`/`win32` 分岐。
- **AC4 (`aidev smoke`・`migration-progress`・独立最終レビュー)**: PASS
  - `DISPLAY=:98 aidev smoke`: pass (exit 0, 19 本)
  - 独立最終レビュー承認後に `T13.vscode` および全提供形態契約が揃う `T8.native-contracts` を `accepted` へ更新し、`migration-progress.py --check` / `test_migration_progress.py` を検証。

## 2. 未確認範囲
- VS Code GUI 本体上での `.vsix` インストール・パネル表示（本コンテナに VS Code GUI 拡張ホストが存在しないため、拡張コア単体＋実 `ts5250-server` 結合試験で検証）。
