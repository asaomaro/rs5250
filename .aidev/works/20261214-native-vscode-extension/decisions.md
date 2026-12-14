# Decisions: 20261214-native-vscode-extension

- D1: VS Code 拡張はネイティブ Rust `ts5250-server` バイナリーを直接起動し、既存のビルド済み Vue UI（`ui/dist`）を Webview 内でホストする。Node.js サーバーや Node.js ランタイム同梱は一切行わず、UI 画面や端末編集ロジックも再発明しない。
- D2: 設定文書拡張子は新規利用者向け native 形式（`.rs5250emu`, `.rs5250prt`, `.rs5250spl`, `.rs5250sql`, `.rs5250ifs`、`version: 1`）とし、旧 `.ts5250*` 形式の自動移行・互換層は持たない。
- D3: VS Code 拡張ホスト本体（GUI）はこのコンテナ内に存在しないため、拡張コア（Custom Editor / `ServiceManager` / `NativeServerClient` / `SecretCrypto` / `webviewHtml`）の単体試験＋実 `ts5250-server`（Node 無し PATH）＋合成 TN5250 対向の実結合試験で受入条件を検証し、VS Code GUI 本体上での `.vsix` 導入は未確認範囲として明記する。
