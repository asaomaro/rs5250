# 事前調査: 20261210-native-vue-webview-hpt

## 原典・現行実装の確認結果

### 1. Rust サーバーの HPT 契約（`crates/server/tests/server.rs:3950-4017`, `3741-3761`）
- 保存設定 `printer_options: {"output_mode": "confirm", "transform_to": "*HP4"}` を指定すると、プリンタージョブは `format: "host_transformed"`, `pages: null` となる。
- `GET /api/printers/{handle}/jobs/{id}/preview` は HTTP `404` を返す。
- `GET /api/printers/{handle}/jobs/{id}/file` は HTTP `200`, `Content-Type: application/octet-stream`, `Content-Disposition: attachment; filename="ts5250-report-{id}.prn"` を返し、本文はホスト送出の不透明バイト列（`0x1b, 0x25, 0xff, 0x00, 0xfe, 0x3c, 0x42, 0x3e` 等のバイナリ）と完全一致する。
- 明示 EOJ 判断（`written` / `cancel`）はどちらもホストへ `PrinterReply::NoError.record()`（`000a12a0010204000001`）を返し、`cancel` 後は対象ジョブの `available` が `false`、`/file` が `404` となる。
- 切断（`DELETE /api/printers/{handle}`）またはログアウト（`DELETE /api/access/sessions/current`）時はハンドルが閉鎖され、保護帳票への `/file` 再取得は拒否（401/404）される。

### 2. 製品 WebView（`web/assets/printer.js`・`crates/desktop/src/main.rs`）
- `web/assets/printer.js:145-173`: `job.format === 'host_transformed'` のとき `availablePreview = false` となり、`#printer-print` は `hidden = true` / `disabled = true`、iframe は生成されない。`#printer-download` は `hidden = false` で `/api/printers/{handle}/jobs/{id}/file` を指す。
- `web/assets/printer.js:207-225`: `resetPrinter()` が切断・ログアウト時に `reports`・`jobs`・`download.href`・iframe・パネル表示を全消去する。
- `crates/desktop/src/main.rs:160-180, 390-409`: 既存の `printer-ui` probe（`visible`/`jobs`/`preview`/`canPrint`/`confirming`/`focused`/`sent`）と `on_download`（`/api/printers/.../file` を `TS5250_PRINTER_DOWNLOAD_DIR` へ `destination.file_name()` で保存し `printer-download-start`/`end` を通知）がそのまま HPT `.prn` ダウンロードへ対応している。**`crates/desktop`・`web/` の製品コード変更は不要。**

### 3. 再利用 Vue（`ui/src/components/PrinterPane.vue`・`ui/src/native/api.ts`）
- `ui/src/native/api.ts:57, 223` は既に `format: 'scs' | 'host_transformed'` を受理する。
- `ui/src/components/PrinterPane.vue:488` は `selectedNativeJob.format === 'host_transformed'` で非プレビュー案内と `/file` ダウンロードリンクを表示し、EOJ 判断バーで `written`/`cancel` を送信できる。
- `scripts/native-vue-client-smoke.py` / `ui/test/native-session-live.ts` に HPT セッション（`transform_to: "*HP4"`, `output_mode: "confirm"`）を追加すれば、実 `ts5250-server` HTTP 対向で Vue ストアの HPT 契約を直接検証できる。

### 4. 移行進捗台帳の更新規約（`docs/migration/policy.md`）
- `T13.printer-hpt-linux`（重み 1/56）の受入条件: 「保存プリンターのHPT形式を実WebViewから取得し、本文と明示EOJ・失効時の消去を確認する。」
- 変更時は前回スナップショットを保存し、`python3 scripts/migration-progress.py --write` → `--check` → `python3 -I scripts/tests/test_migration_progress.py` を通過させる。
