# Research — `20261212-native-host-ui-linux`

## 1. 既存 Vue 資産（`ui/src/`）と旧 API 呼び出しの実態
直接確認した既存再利用対象と旧 URL 呼び出し一覧：
1. `ui/src/components/LauncherPane.vue`:
   - L106–109 の `openFeature` が全機能に対し `MSG_NATIVE_UNAVAILABLE` を返して抑止中。
   - `tabIdFor(id, scoped)` と `makePaneTabId(id, sys)` が既に存在し、`PanePool.vue` は `list:` / `sql:` / `ifs:` / `spool:` / `cmd:` の各タブを自動マウントして `:system` と `:active` を配る。
2. `ui/src/components/HostListPane.vue`:
   - `POST /api/host/list/${kind.value}`（`jobs` / `objects` / `users`）を呼ぶ。
   - 未結線サブ操作: `POST /api/host/action`（ジョブ保留・解放・終了、オブジェクト削除 `object-delete`）。
3. `ui/src/components/SqlPane.vue` + `ui/src/sqlColumns.ts`:
   - `POST /api/host/sql`（実行）、`POST /api/host/sql/${id}/next`（カーソル継続）、`POST /api/host/sql/warm`（暖機、暗黙通信）、`DELETE /api/host/sql/${id}`（アンマウント時、暗黙通信）。
   - `sqlColumns.ts` L54 が補完候補用に `POST /api/host/sql` を暗黙呼び出しする。
4. `ui/src/components/IfsPane.vue` + `ui/src/ifsApi.ts`:
   - `POST /api/host/ifs/list`, `POST /api/host/ifs/read` のほか、`GET /api/host/ifs/limits`（暗黙通信）、書込・削除・フォルダ作成・アップロード・リネーム・ダウンロード・ZIP を呼ぶ。
5. `ui/src/components/SpoolPane.vue`:
   - `POST /api/host/spools`, `POST /api/host/spool/content` を呼ぶ。
   - 未結線サブ操作: `POST /api/host/spool/pdf`, `POST /api/host/spool/html`。
   - スプール本文は現行 Rust `/api/host/spool/read` が `bytes_base64`（SCS バイト列）を返すため、UI 側で安全な表示用テキスト／論理ページへ整形して既存の `ReportText.vue` に渡す（`SpoolRow` に `systemName` / `createdDate` / `createdTime` を保持し、`spool/read` の完全修飾 ID へ渡す）。
6. `ui/src/components/CommandPane.vue`:
   - 現行実装は `POST /api/host/command/template` → `POST /api/host/command/build` → `POST /api/host/command/run` の 3 段階であり、`v-if="tpl"` によりテンプレート取得前は実行 UI が隠れている。
   - 直接 CL コマンド文字列を入力して `POST /api/host/command` を実行する最小欄を追加し、`template` / `build` は明示抑止する。

## 2. 現行 Rust `/api/host/*` 契約（`crates/server/src/application/host/{ops,services}.rs`）
- 全エンドポイント共通: `system: Identifier`, `selection: { scope: "personal" | "shared" }`, `credentials: { user, password } | { user, use_stored_credential: true }`（`use_stored_credential` は `Scope::Shared` 専用・`password` と排他）, 任意の `timeout_ms`・`ports`。
- エラー応答: `400` / `401` / `403` / `409 CONFLICT`（TLS CA 未設定または共有保存資格情報未設定）/ `422 HOST_REJECTED` / `429` / `502` / `504 HOST_TIMEOUT`。
- `POST /api/host/lists/objects` → `{ entries: [{ name, library, object_type }], completion, host_total?, cleanup }`
- `POST /api/host/lists/users` → `{ entries: [{ profile, kind, has_members, description, groups }], completion, cleanup }`
- `POST /api/host/lists/jobs` → `{ entries: [{ name, user, number, status, job_type, subtype }], completion, cleanup }`
- `POST /api/host/lists/spools` → `{ entries: [{ name, spool_number, job_name, job_user, job_number, system_name, created_date, created_time, status, total_pages, size_bytes, output_queue, output_queue_library, user_data, form_type }], completion, cleanup }`
- `POST /api/host/sql/query` → `{ columns: [{ name, type_code }], rows: Value[][], truncated, update_count }`
- `POST /api/host/ifs/list` → `{ entries: [{ name, kind, size_bytes }], truncated }`
- `POST /api/host/ifs/read`（`mode: "text"` / `"bytes"`）→ `{ mode, text?, bytes_base64?, bytes_read, ccsid?, eof }`
- `POST /api/host/spool/read` → `{ bytes_base64, bytes_read, eof, cleanup }`
- `POST /api/host/command` → `{ return_code, disposition, messages: [{ code_point, severity, field_count, fields_base64 }] }`

## 3. ビルド・検証環境
- Bun 1.4.5: `/tmp/rs5250-vue-research/bun-linux-x64/bun`（`PATH=/no-node-runtime` で `ui/build.ts` が公式 `vue-tsc` + Vite を実行）。
- Xvfb `:98` (`1280x800x24`) + system `/usr/bin/python3`（gi / GTK3 / WebKit2 4.1）が利用可能。
