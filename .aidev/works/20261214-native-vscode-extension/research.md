# Research: 20261214-native-vscode-extension

- 移行元 `../ts5250/vscode-extension/` は Custom Editor（5 拡張子）・`ServiceManager`（ロックファイル＋参照カウント＋ハートビート）・`ExtensionSecretCrypto`（AES-256-GCM）・`webviewHtml`（CSP＋iframe）の責務構成を持つが、Node.js ランタイム同梱と Node.js サーバー起動、旧 REST API に依存していた。
- 現行 Rust `ts5250-server`（`crates/server/src/main.rs`, `crates/server/src/lib.rs`, `crates/server/src/application/mod.rs`）は `--web-root ui/dist --port 0 --state-dir <dir>` で起動し、stderr に `listen http://127.0.0.1:<port>` を出力、`/healthz`・既存ビルド済み Vue `ui/dist`・`/api/*`（`/api/access`, `/api/settings`, `/api/terminals`, `/api/printers`, `/api/host`, `/api/hllapi`, `/api/mcp`）を提供する。
- 開発・試験ランナーとして `/tmp/rs5250-vue-research/bun-linux-x64/bun` が利用可能であり、`bun test` で TypeScript 単体・結合試験を直接実行できる（製品実行時の `ts5250-server` は `PATH=/no-node-runtime` で Node 非依存実行を検証する）。
