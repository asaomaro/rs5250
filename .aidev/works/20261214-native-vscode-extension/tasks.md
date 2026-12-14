# Tasks: VS Code 拡張（native `ts5250-server` + 既存 Vue `ui/dist` 結線）

- [x] T1: `vscode-extension/` 配下の全モジュール（`package.json`, `tsconfig.json`, `src/{schema,secretCrypto,serviceManager,nativeClient,webviewHtml,rs5250EditorProvider,extension}.ts`）および単体・実 `ts5250-server` 結合試験（`test/{unit,native-integration}.test.ts`）を実装し、`bun test`・型検査・`DISPLAY=:98 aidev smoke` を完了する
      対象: `vscode-extension/**`
      壊れ得る操作: なし（新規 `vscode-extension/` パッケージ）
      確認: `bun test`（単体＋実 `ts5250-server` Node無しPATH 結合試験）、`DISPLAY=:98 aidev smoke`
      AC: AC1, AC2, AC3, AC4
