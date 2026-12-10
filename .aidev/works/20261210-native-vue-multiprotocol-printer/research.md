# 調査: 既存Vueとnative TN3270・VT・5250プリンターAPIの境界

## 調べた問いと事実
- F1: **Rust `/api/terminals` の TN3270 / VT 公開形式**（`crates/server/src/terminal/saved_display.rs` および `crates/server/src/application/terminals.rs` を一次確認）。
  - `POST /api/terminals` は `{session, selection: {scope}}` を受け取り、保存設定の `kind` (`display` / `tn3270` / `vt`) に応じて `ConnectPlan` を自動選択し `{handle}` を返す。
  - `GET /api/terminals/{handle}` は `protocol: "tn3270" | "vt"` と `view: VersionedFrame`（`version`, `input_version?`（VTのみ `"vt-<n>"`）, `rows`, `cols`, `cells: [text | null, width, fg, bg, flags][]`, `cursor`, `input_masked`, `locked`, `insert`, `alternate`）を返す。
  - `flags` ビットは `REVERSE(1<<0)`, `UNDERLINE(1<<1)`, `BLINK(1<<2)`, `BOLD(1<<3)`, `DIM(1<<4)`, `ITALIC(1<<5)`, `STRIKE(1<<6)`, `PROTECTED(1<<7)`, `HIDDEN(1<<8)`, `FIELD(1<<9)`。
  - 3270 のフィールド開始位置は `flags & FIELD`（開始属性セル）と後続セルの `PROTECTED`/`HIDDEN` フラグから安全に復元できる（非表示セルはサーバー側で `character: None` かつ `HIDDEN` 済み）。
- F2: **Rust `/api/terminals/{handle}/input` の TN3270 / VT 入力契約**（`crates/server/src/terminal/input.rs` を一次確認）。
  - TN3270 (`Tn3270Action`): `version`（`view.version`）＋ `action`（`{type: "text", text}` / `{type: "key", key}` / `{type: "aid", key: "Enter"|"Clear"|"PA1".."PA3"|"F1".."F24"}` / `{type: "cursor", row, column}`）。
  - VT (`VtAction`): `version`（`text`/`paste`/`key` は `view.input_version`、`resize` は `view.version` — `SavedAction::uses_vt_input_version`）＋ `action`（`{type: "text", text}` / `{type: "paste", text}` / `{type: "key", key, modifiers: {shift, alt, control}}` / `{type: "resize", rows, columns}`）。
  - 事前版不一致は HTTP 409 `{"error": "STALE_DISPLAY"}`。先行 work D9 で `NativeApi.decode()` が `error` キーも固定コード受理する修正済み。
- F3: **Rust `/api/printers` の 5250 プリンター契約**（`crates/server/src/application/printers.rs`, `crates/server/src/printer/{mod,report,decision}.rs` を一次確認）。
  - `POST /api/printers`（`{session, selection: {scope}}`）→ `{handle, state: "connecting"}`。
  - `GET /api/printers/{handle}` → `Summary { handle, label, state, failure, jobs: ReportSummary[], evicted_jobs, last_evicted_job, last_decision, abandoned_decision }`。
  - `ReportSummary { id, format: "scs"|"host_transformed", pages, boundary: "eoj"|"clear", truncated, available, judgment: "flushed"|"awaiting" }`。
  - `GET /api/printers/{handle}/jobs/{job}/preview`（SCS のみ、CSP 付き `text/html; charset=utf-8`）および `/file`（`attachment`、`html` または `.prn`）。
  - `POST /api/printers/{handle}/jobs/{job}/decision`（`{decision: "written"|"cancel"}`）→ `Receipt { job, decision, accepted, delivery }`。409 `STALE_JOB` / `PRINTER_BUSY` は再送しない。
  - `DELETE /api/printers/{handle}` → `{state: "closed"}`。
- F4: **元 Vue 側の既存コンポーネントと store**（`ui/src/components/{VtPane,PrinterPane,ConfigCard,EmulatorPane}.vue`, `ui/src/stores/{vt,sessions,systems}.ts`, `ui/src/native/settings.ts` を一次確認）。
  - `VtPane.vue` は `vtStore`（`VtViewState` の `lines: VtRunView[][]`）を描画し、`onKeydown`/`onCompositionEnd`/`onPaste`/`scheduleResize` で入力を送る。`VersionedFrame` のセル配列を `VtRunView[][]` に投影すれば描画ロジックをそのまま再利用できる。
  - `PrinterPane.vue` は `sessionsStore` の `reports` / `state` / 選択帳票を表示し、ボタン操作でテキスト保存・PDF・印刷・停止/開始・再試行/取消を行う。native プリンター時は `/api/printers/{handle}/jobs/{job}/preview` を iframe で表示し、`/file` ダウンロードと `/decision`（`written`/`cancel`）を元のツールバー/警告バー導線へ結線できる。
  - `settingsForVue`（`ui/src/native/settings.ts`）は既に `tn3270`/`vt`/`printer` の読み取りに対応済み。`systems.ts` の `createSession`/`updateSession` と `ConfigCard.vue` の `select` 選択肢を有効化すれば設定 CRUD が揃う。

## 実装アンカー
- A1: `ui/src/native/api.ts` — TN3270/VT 入力型、`/api/printers` API クライアントメソッド
- A2: `ui/src/native/frame.ts`（新規）— `VersionedFrame` の検証、TN3270→`ScreenSnapshot` 投影、VT→`VtViewState` (`VtRunView[][]`) 投影
- A3: `ui/src/native/terminal-client.ts` / `ui/src/native/printer-client.ts`（新規） / `ui/src/native/vue-session.ts` — 3270/VT/Printer のハンドル所有・ポーリング・409 非切断・閉鎖/ログアウト時破棄
- A4: `ui/src/stores/systems.ts`, `ui/src/components/ConfigCard.vue`, `ui/src/composables/openConfigured.ts` — 3270/VT/Printer の設定 CRUD と接続入口
- A5: `ui/src/session-controller.ts`, `ui/src/components/{EmulatorPane,VtPane,PrinterPane}.vue`, `ui/src/stores/sessions.ts` — 3270 入力送信・VT 打鍵/貼付/リサイズ・Printer プレビュー/取得/EOJ判断
- A6: `ui/test/native-*.test.ts`, `scripts/native-vue-client-smoke.py`, `scripts/terminal-webview-smoke.py`, `ui/provenance.json`

## 未確認と後続
- Windows（WebView2）・実機・OS IME・HPT WebView 結合・自動 PDF/自動印刷・表示端末との関連付け自動起動は本 work の対象外・未確認として残す。
