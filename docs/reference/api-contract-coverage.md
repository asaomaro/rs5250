# native製品の公開境界と実装状況

新規利用者向けのRust製品です。旧NodeのREST/WS/MCP/TS API・保存形式・初回移行の互換層は本体へ持ちません。

| 境界 | 現在の実装範囲 |
|---|---|
| HTTP / 認証 / 管理 | `GET /healthz`、`GET /api/version`、認証・アカウント・個人トークン発行/失効（`/api/me/token`）、管理API（`/api/admin/{sessions,logs}`）、設定・マクロCRUD、既存Vueビルド資産（`ui/dist`、`embed.html`含む）の組込配信 |
| 端末 / プリンター | TN5250 / TN3270 / VT セッション管理（`/api/terminals/*`, `/api/sessions/{handle}/close`）、仮想プリンター（`/api/printers/*`, 帳票プレビュー/HTML/Unicode・日本語DBCS対応PDFダウンロード、OS印刷 Linux/macOS CUPS・Windows Spooler） |
| MCP | `POST /api/mcp`、Streamable HTTP `/mcp`（`POST` 単体・バッチ/`Mcp-Session-Id`、`GET` SSE、`DELETE`）、および `rs5250-server mcp-stdio`。設定・端末・プリンター・Hostserverを網羅する62ツールを提供 |
| Hostserver | `/api/host/*` 経由で Signon・Command・ProgramCall・PCML（parse/call）・QGY一覧（objects/users/jobs/spools）・メンバー一覧・SQL（query/explain/plans）・IFS（limits/list/read/write/mkdir/rename/delete）・Spool（read/html/pdf/delete）・DTAQ（attributes/send/receive/create/clear/delete）・ジョブ/スプール操作（action）を提供 |
| HLLAPI / CLI / TUI | `POST /api/hllapi`（28 EHLLAPI関数）、`rs5250ctl` CLI、`rs5250-server tui`（Unix/Windows raw mode・ANSI SGR・F13–F24・5250拡張キー・VT Ctrl透過） |
| Desktop / VS Code | Tauri デスクトップ（ネイティブメニュー・Linux/Windows/macOS保存ダイアログ）、VS Code 拡張（`.rs5250*` カスタムエディタ・コマンド・iframe sandbox） |

起動例は `cargo run -p ts5250-server -- --web-root ui/dist`（または組込資産利用時は引数省略）です。製品起動にNode.jsは不要です。

[contracts/api](../../contracts/api/README.md) の旧登録・宣言・観測数はアーカイブです。
