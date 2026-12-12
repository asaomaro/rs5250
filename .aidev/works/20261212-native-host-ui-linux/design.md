# Design — `20261212-native-host-ui-linux`

## 1. 新規追加モジュール（最小・責務特化）

### 1.1 `ui/src/native/host-api.ts`
現行 Rust `/api/host/*` 専用の薄いクライアント。旧 Node.js REST/WS URL へのフォールバックは一切持たない。
- `parseHostTarget(systemRef: string): { system: string; selection: { scope: NativeScope } }`:
  - `parseSettingsRef(systemRef)`（`ui/src/native/settings.ts`）を使い、`shared:foo` → `{ system: "foo", selection: { scope: "shared" } }`、`personal:foo` → `{ system: "foo", selection: { scope: "personal" } }` に変換。不正参照は `HostApiError(0, "INVALID_SYSTEM", ...)`。
- `HostCredentialsInput`: `{ user: string; password: string }` | `{ user: string; use_stored_credential: true }`。
  - `validateCredentials(scope, entry)`: `user.trim()` が空ならエラー、`use_stored_credential: true` は `scope === "shared"` のみ許可（`personal` では拒否・パスワードは非送信）、`use_stored_credential: false` 時は `password` 非空を要求。
- `HostApiError`: `{ status: number; code: string; message: string }`。
  - Rust の 2 系統のエラー JSON 形式を両方解釈する：
    1. `ApiError` 形式: `{ error: string, code: string }`（400/401/403/404/409/413/429/503）
    2. `HostApiError::Host` 形式: `{ error: { code, message, kind, phase, delivery, host_return_code? } }`（400/422/502/503/504）
  - ステータス／コード別の安全な日本語メッセージへ統一し、パスワード本文や生バイト列を一切エラー文言に含めない：
    - `401` → 「再ログインが必要です」
    - `403` → 「この操作を行う権限がありません」
    - `409` → 「TLS 証明書または保存済み資格情報が未設定のため接続できません（平文への自動切替は行いません）」
    - `422` (`HOST_REJECTED`) → 「ホストが認証または要求を拒否しました」
    - `429` → 「ホストサービスへの同時要求上限に達しました。少し待ってから再試行してください」
    - `504` (`HOST_TIMEOUT`) → 「ホストからの応答がタイムアウトしました」
- `AbortError`（`signal.aborted`）時は `HostApiCancelledError` を投げ、呼び出し元で「エラーではなく中断」として静かに扱う。
- 公開メソッド（全メソッド `signal?: AbortSignal` 対応、`credentials: "same-origin"`）:
  - `listJobs(systemRef, creds, query, signal)` → `POST /api/host/lists/jobs`
  - `listObjects(systemRef, creds, query, signal)` → `POST /api/host/lists/objects`
  - `listUsers(systemRef, creds, query, signal)` → `POST /api/host/lists/users`
  - `listSpools(systemRef, creds, query, signal)` → `POST /api/host/lists/spools`
  - `readSpool(systemRef, creds, target, signal)` → `POST /api/host/spool/read`
  - `querySql(systemRef, creds, query, signal)` → `POST /api/host/sql/query`
  - `listIfs(systemRef, creds, query, signal)` → `POST /api/host/ifs/list`
  - `readIfs(systemRef, creds, query, signal)` → `POST /api/host/ifs/read`
  - `runCommand(systemRef, creds, query, signal)` → `POST /api/host/command`
- `decodeSpoolPages(bytesBase64: string): { rows: number; cols: number; lines: string[] }[]`:
  - Base64 デコードしたバイト列から `ReportText.vue` 用の `LogicalPage[]` を組み立てる。
  - SCS 制御（`0x0C` 改頁、`0x15` NL、`0x0D` CR、`0x25` LF、`0x2B` マルチバイト制御列スキップ、`0x0E`/`0x0F` SO/SI スキップ）および可視 UTF-8（厳格 `TextDecoder("utf-8", { fatal: true })` で可視文字のみの場合）または EBCDIC 037 基本文字への安全な変換を行い、`\f` / `0x0C` でページ分割して `LogicalPage[]` を返す。

### 1.2 `ui/src/stores/hostCredentials.ts`
- `reactive` なメモリ内マップ（`Map<string, { user: string; password: string; useStored: boolean }>`）。`localStorage` / `sessionStorage` へは一切書き込まない。
- `trackAbort(controller: AbortController)` / `untrackAbort(controller)`: 進行中の `/api/host/*` リクエストを登録。
- `watch(() => authStore.identity, () => { ... }, { flush: "sync" })`:
  1. すべての進行中 `AbortController` を `abort()` して集合を空にする。
  2. 全システム分のメモリ内資格情報を `clear()` する（パスワード文字列参照も破棄）。
  3. ワークスペースに開いているホスト系ペインタブ（`list:` / `sql:` / `ifs:` / `spool:` / `cmd:`）をスナップショット取得（`workspaceStore.groups().flatMap(g => [...g.tabs])`）した上で `workspaceStore.closeSession(tab)` で閉じ、`PanePool` にアンマウントさせて表示済みホスト結果を次ユーザーへ持ち越さない。
- `clearSystem(systemRef)` / `clearAll()` で利用者が明示的に即時消去できる。

### 1.3 `ui/src/components/HostCredentialBar.vue`
- 5 ペイン上部へ置く最小の共通資格情報入力バー（既存 `styles.css` の `--line` / `--card` / `--muted` に合わせる）。
- Props: `system?: string`, `busy?: boolean`, `onCancel?: () => void`。
- 入力要素:
  - ユーザー名 `<input type="text" autocomplete="off" data-host-user>`
  - パスワード `<input type="password" autocomplete="off" data-host-password>`（`useStored` が `true` の間は `disabled`、切替時にパスワード文字列を送信しない）
  - 共有システム（`parseSettingsRef(system)?.scope === "shared"`）のみ表示する「保存資格情報を使う」チェックボックス（`data-host-use-stored`）
  - 「消去」ボタン（`data-host-cred-clear`）
  - `busy` 中に表示する「中断」ボタン（`data-host-cancel`）

## 2. 既存 Vue コンポーネントの最小結線（再利用・差分最小化）

### 2.1 `ui/src/components/LauncherPane.vue`
- `NATIVE_HOST_FEATURES = new Set(["list:jobs", "list:objects", "list:users", "sql:query", "ifs:files", "spool:files", "cmd:prompt"])`。
- `openFeature(id, scoped = true)`:
  - `scoped && NATIVE_HOST_FEATURES.has(id)` のとき、`tab = tabIdFor(id, true)` を `workspaceStore.groupOf(tab)` で確認し、既存タブがあれば `workspaceStore.setActiveTab(g.id, tab)` + `workspaceStore.focus(g.id)`、無ければ `workspaceStore.addSession(tab, systemsStore.menuSystem)` で開く。`workspaceStore.showLauncher = false` にし `openConfigured.error.value = ""` とする。
  - それ以外（未結線機能・管理画面）は従来どおり `openConfigured.error.value = MSG_NATIVE_UNAVAILABLE` を出す。

### 2.2 `ui/src/components/HostListPane.vue`
- 上部に `<HostCredentialBar>` を配置。
- `load()`: 既存の `fetch("/api/host/list/...")` を `nativeHostApi.listJobs / listObjects / listUsers` へ差し替え。再実行・明示キャンセル・`onUnmounted` で `AbortController` 中断＋シーケンス番号で遅延応答を破棄。
  - ジョブフィルタ: `"*"` → `job_type` 省略、`"B"` → `"batch"`、`"I"` → `"interactive"`。`JobEntryView`（nullable `status`/`job_type`/`subtype`）→ `JobRow` へ変換。
  - オブジェクトフィルタ: `library` / `object_type` を渡し、`ObjectEntryView`（`object_type`）→ `ObjectRow`（`type`）へ変換。
  - ユーザーフィルタ: `"*USER"` → `kind: "users"`、`"*GROUP"` → `kind: "groups"`、`"*MEMBER"` は現行 UI にグループ指定欄が無いため `kind: "all"` として扱うか `<option value="*MEMBER" disabled>` にして 400 を防ぐ（本設計では `"*ALL"` 相当として `kind: "all"` を提供し `"*MEMBER"` を disabled 化）。`UserEntryView`（`profile`, `kind`, `has_members`, `description`, `groups`）→ `UserRow`（`name`, `isGroup`, `groupProfile`, `text`）へ変換。
- 既存の `act`（`/api/host/action`: ジョブ保留/解放/終了、オブジェクト削除 `object-delete`）は旧 URL へ送らず `MSG_NATIVE_UNAVAILABLE` を `actionResult` へ表示し、該当ボタンを `disabled` にする。

### 2.3 `ui/src/components/SqlPane.vue` & `ui/src/sqlColumns.ts`
- 上部に `<HostCredentialBar>` を配置。
- `warmUp()`（`/api/host/sql/warm`）と `onUnmounted` 内の `DELETE /api/host/sql/:id` を撤去し、`onUnmounted` では進行中 `AbortController` のみ中断する。
- `ui/src/sqlColumns.ts`: 補完用の暗黙 `fetch("/api/host/sql")` を無効化（空配列返却）し、旧 URL への自動通信をゼロにする。
- `SqlPane.vue` 内の Visual Explain（`explain('run')`, `explain('no-rows')` → `planApi.ts` `/api/host/sql/explain`）および `createIndex`（`planApi.ts` `runSql` → `/api/host/sql`）は旧 URL へ送らず明示抑止（`MSG_NATIVE_UNAVAILABLE` 表示＋ボタン無効化）。
- `execute`（SQL 実行）: 既存の `fetch("/api/host/sql")` を `nativeHostApi.querySql` へ差し替え、`SqlQueryResponse`（`columns: { name, type_code }[]`, `rows: Value[][]`, `truncated`, `update_count`）を既存 `SqlResultTable.vue` と CSV 出力が期待する形式へ変換する：
  - `Column`: `{ name: c.name, typeName: String(c.type_code), nullable: true }`
  - `Row`: 各行 `Value[]` を `columns[i].name` キーの `Record<string, Cell>` へ変換（重複列名は一意キー化）
  - `columns.length === 0 && update_count !== null`: `ResultTab.execute` として件数表示
- `loadMore`（`/api/host/sql/:id/next`）は `hasMore = false` とし旧 URL を呼ばない。

### 2.4 `ui/src/components/IfsPane.vue`, `ui/src/ifsApi.ts`, `ui/src/composables/{useIfsTree,usePreview}.ts`
- `IfsPane.vue` 上部に `<HostCredentialBar>` を配置。起動時の無条件 `openPath(initialPath || "/")` は資格情報が未入力の場合スキップし（資格情報入力後に「再読込」またはパス確定で実行）、タブを開いた直後の誤エラーを防ぐ。
- `ifsApi.ts`:
  - `fetchLimits()`（`GET /api/host/ifs/limits`）は旧 URL へ通信せず固定既定上限（読込 64 KiB）を返す。
  - `listFiles(source, path, opts)` → `hostCredentialsStore.requireFor(source.system)` と `nativeHostApi.listIfs` を呼び、`IfsListResponse`（`{ entries: { name, kind, size_bytes }[], truncated }`）を `IfsListResult`（`entries: IfsEntry[]`, `hasMore: truncated`, `canContinue: false`）へ変換。
  - `readFile(source, path, opts)` → `nativeHostApi.readIfs`（`mode: "text"`）を呼び、既存 `ReadResult` へ変換。
  - 未結線操作（`writeFile`, `deleteFile`, `deletePlan`, `makeDirectory`, `uploadTree`, `renamePath`, `downloadUrl` / ダウンロード, `zipFolder`）は旧 URL へ一切通信せず即 `IfsRequestError(501, { code: "UNSUPPORTED", error: MSG_NATIVE_UNAVAILABLE })` を投げる。
- `useIfsTree.ts` / `usePreview.ts`: `AbortController` を管理し、`HostApiCancelledError` はエラー表示にせず中断として静かに扱い、`onUnmounted` で中断する。`IfsPane.vue` の書込・削除・フォルダ作成・アップロード・リネーム・ダウンロード・ZIP ボタンは明示無効化する。

### 2.5 `ui/src/components/SpoolPane.vue`
- 上部に `<HostCredentialBar>` を配置。
- `SpoolRow` に `systemName`, `createdDate`, `createdTime` を保持。
- `load()` → `nativeHostApi.listSpools`（`/api/host/lists/spools`）へ差し替え：
  - `ListSpoolsRequest` は `deny_unknown_fields` で `status` フィールドを持たないため `status` は送信せず、`fStatus` は取得済み `rows` のクライアント側フィルタ（または無効化）として扱う。
  - `output_queue` と `output_queue_library` は片方のみ指定すると Rust が `400` を返すため、片方のみ入力時は送信前に分かりやすい日本語エラーを出す。
- `select(r)` → `nativeHostApi.readSpool`（`/api/host/spool/read`）へ差し替え、`decodeSpoolPages(res.bytes_base64)` で論理ページ化し既存 `ReportText.vue` へ渡す。
- `download(kind)`（`/api/host/spool/pdf`, `/api/host/spool/html`）は旧 URL へ送らず明示抑止（ボタン無効化＋ `MSG_NATIVE_UNAVAILABLE`）。
- `listSeq` / `contentSeq` に加えて `AbortController` で再実行・中断・アンマウント時に即時キャンセルする。

### 2.6 `ui/src/components/CommandPane.vue`
- 上部に `<HostCredentialBar>` を配置。
- 既存の `CommandPane.vue` のスタイル・結果表示（`returnCode`, `success`, `messages`）を再利用しつつ、画面上部から直接 CL コマンド文字列（例: `DSPLIBL`）を入力して「実行」できる入力欄・実行ボタンを追加し、`nativeHostApi.runCommand`（`POST /api/host/command`）へ結線する。
  - `CommandResponse`（`{ return_code, disposition, messages: [{ code_point, severity, field_count, fields_base64 }] }`）を `success = return_code === 0`、各 `CommandMessageView` を `{ id: "0x" + code_point.toString(16), severity, text: ... }` へ変換して既存結果欄へ描画する。
- 従来の `fetchTemplate()`（`/api/host/command/template`）、`build()`（`/api/host/command/build`）、旧 `run()`（`/api/host/command/run`）は旧 URL へ一切通信せず明示抑止する。

## 3. AC 対応と検証計画
- AC1: `LauncherPane.vue` 7 入口結線・未結線抑止・全旧 URL 通信ゼロ（`bun test` + `host-ui-webview-smoke.py` でリクエスト URL ログを全検査）。
- AC2: 5 機能（一覧 3 種・SQL・IFS 一覧/読込・スプール一覧/読込・コマンド実行）の成功描画（`bun test` + `host-ui-webview-smoke.py` で実 `ts5250-server`＋合成 Hostserver 応答の DOM 描画を検証）。
- AC3: メモリ内限定保持・`localStorage`/`sessionStorage` 空確認・パスワードマスク・共有限定保存資格情報トグル・ログアウト時の資格情報即時消去・進行中中断・ホストタブ閉鎖（`bun test` + `host-ui-webview-smoke.py`）。
- AC4: 未入力・`401/403`・`409 CONFLICT`（TLS fail-closed）・`422 HOST_REJECTED`・`504 HOST_TIMEOUT` のエラー表示と継続操作、明示キャンセル／再実行／アンマウント時の中断（`bun test` + `host-ui-webview-smoke.py`）。
- AC5: `PATH=/no-node-runtime bun ui/build.ts`（公式 `vue-tsc` + Vite）、`bun test ui/test/native-host-api.test.ts`、`DISPLAY=:98 python3 scripts/host-ui-webview-smoke.py`、`DISPLAY=:98 aidev smoke`、および既存 Vue 比較記録。
