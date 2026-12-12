# Test Result — `20261212-native-vue-windows-ui`

- 対象 HEAD（分岐元）: `a7792aa`
- Windows `ts5250-server.exe` SHA-256: `f533c2b0ba0dba6189fdc0346026c0a2ccac26582fb5a58dbca93c1cb8ab9c8d`

## 受け入れ基準（AC）検証結果

| AC | 検証内容 | コマンド | 結果 |
|---|---|---|---|
| AC1 | Windows MSVC `customization` + `host_api` 結合試験 | `cargo.exe test -p ts5250-server --test customization --test host_api --offline --locked` | PASS (`3 passed` + `5 passed`, 警告 0) |
| AC2 | `T13.customization-windows`（既存 Vue `ui/dist`、テーマ再起動永続化・キー割当・暗号化マクロ記録/再生/削除） | `C:\Windows\py.exe -3 -I scripts\customization-webview-smoke.py` | PASS (`exit 0`, `host_records_verified: 3`, `nodefree_server: true`) |
| AC3 | `T13.host-ui-windows`（既存 Vue `ui/dist`、全 5 ペイン・422・TLS fail-closed 409・ログアウト消去・旧 URL 0 件） | `C:\Windows\py.exe -3 -I scripts\host-ui-webview-smoke.py` | PASS (`exit 0`, `webview: "windows-edge-cdp"`, `legacy_url_hits: 0`) |
| AC4 | Linux WebKitGTK 非回帰・`aidev smoke`・独立最終レビュー・台帳更新 | Linux `customization-webview-smoke.py` + `host-ui-webview-smoke.py` + `DISPLAY=:98 aidev smoke` | PASS（Linux 両スクリプト通過 + `aidev smoke` 19 本 pass、独立最終レビュー後に台帳更新） |

## 境界・未確認範囲
- 実 IBM i ホスト接続・OS IME 入力・通常配信先 `web/` の切替は対象外である。
- 新規 UI の再発明は行わず、既存 Vue.js ビルド資産 `ui/dist/` をそのまま配信・検証した。
- 秘密・資格情報・実機本文は一切記録していない。
