# 仕様策定: 20261210-native-vue-webview-hpt

## 設計方針
- 事前調査（`research.md` 1〜3 節）で確認したとおり、Rust サーバー（`crates/server/tests/server.rs:3950-4017`）・デスクトップ（`crates/desktop/src/main.rs:160-180,390-409`）・通常配信画面（`web/assets/printer.js:49,145-173,207-225`）は HPT（`transform_to: "*HP4"`）契約を実装済みである。不要な製品コード変更を行わず、既存の Linux 実 WebView smoke（`scripts/terminal-webview-smoke.py`）と再利用 Vue 実 HTTP smoke（`scripts/native-vue-client-smoke.py`, `ui/test/native-session-live.ts`）へ HPT 検証経路を追加する。
- 実 WebView 結合で製品側の欠陥が顕在化した場合のみ最小限の修正を行う。
- 全検証と独立レビューの完了後、`docs/migration/policy.md` に従い前回スナップショットを保存したうえで進捗台帳（`docs/migration/progress.json` / `docs/migration/progress.md`）の `T13.printer-hpt-linux` を受入済みへ更新する。

## 変更設計

### 1. Linux 実 WebView HPT 検証（`scripts/terminal-webview-smoke.py`）
- CLI 引数 `--printer-hpt` を追加（`--printer` と併用し、`--printer-io` / `--printer-download-only` / `--vue` / `--multiprotocol` / `--associated-printer` とは排他）。
- `configure_accounts(..., printer_hpt=True)`:
  - 保存プリンターセッションの `printer_options` に `{"output_mode": "confirm", "transform_to": "*HP4"}` を設定する（契約出典: `crates/server/tests/server.rs:3964`）。
- `printer_hpt_host(listener, events)`:
  - 合成 HPT プリンター対向として以下を実行する:
    1. Telnet BINARY 交渉＋`I902` 起動応答。
    2. 1 件目の HPT データレコードとして不透明バイナリ `bytes([0x1b, 0x25, 0xff, 0x00, 0xfe, 0x3c, 0x42, 0x3e])`（IAC エスケープ・NUL・非 UTF-8・`<B>` を含む）を送出し、`PrinterReply::NoError`（`000a12a0010204000001`）を受信確認。
    3. 1 件目 EOJ レコード（flags=8）を送出し `events.put('report1')`。クライアントの明示判断 `written` に対応する EOJ 判断応答（`PrinterReply::NoError`）受信で `events.put('written decision')`。
    4. 2 件目の HPT データレコード `bytes([0x1b, 0x45, 0x00, 0x7f, 0xab])` と EOJ レコード（flags=8）を送出し `events.put('report2')`。クライアントの明示判断 `cancel` に対応する EOJ 判断応答（`PrinterReply::NoError`）受信で `events.put('cancel decision')`。
    5. クライアント切断後に EOF（`peer.recv(1) == b''`）を確認し `events.put('closed')`。
- `verify_printer_hpt(...)`:
  1. 既存 `--printer-download-only`（`scripts/terminal-webview-smoke.py:1765`, `crates/desktop/src/main.rs:390-409`）と同じく `TS5250_PRINTER_DOWNLOAD_DIR`（一時ディレクトリ）を `ts5250-desktop` に渡して起動する。
  2. `testadmin` でサインイン → 保存プリンターを開く → `report1` 到着・`jobs == 1` を確認。
  3. `#printer-jobs` で 1 件目を選択し、`preview == False` かつ `canPrint == False`（HPT 非プレビュー）を確認。
  4. `#printer-download` を操作（Tab → Return）し、`TS5250_PRINTER_DOWNLOAD_DIR / 'ts5250-report-1.prn'`（`crates/server/tests/server.rs:3998` の `Content-Disposition` 契約）が保存され、バイト列がホスト送出値と完全一致すること、かつダウンロード時点では `host_events` が空（EOJ 判断応答が未送信）であることを確認。
  5. `#printer-written` で確認ダイアログを開き `Escape` で取り消しても EOJ 判断応答が送られないことを確認したのち、`written` を確定し `written decision` を確認。
  6. `report2` 到着後、`#printer-jobs` で 2 件目を選択し、`#printer-cancel` から明示判断 `cancel` を確定して `cancel decision` を確認。
  7. プリンター切断（`#terminal-close`）を実行し、`closed`（ソケット EOF）および DOM 上の `!visible && !preview`（`web/assets/printer.js:207-225` の `resetPrinter()` による消去）と、切断直後に保持していた 1 件目 `/file` への再取得が HTTP `404` となることを確認する。さらにログアウト（`#account-signout`）を実行し、ロールが `guest` へ戻り認証済みセッションが失効することを確認する。
  8. 既存の `--printer`（`scripts/terminal-webview-smoke.py:1788`）と同様に 2 回連続実行で再現性を確認する。

### 2. 再利用 Vue の実 HTTP HPT 検証（`scripts/native-vue-client-smoke.py`, `ui/test/native-session-live.ts`）
- 既存 4 系統（5250・TN3270・VT・5250 SCS プリンター、`scripts/native-vue-client-smoke.py:78-84`）に加え、5 つ目の合成対向 `listener_printer_hpt` を追加し、HPT 不透明バイト列（`0x1b, 0x25, 0xff, 0x00, 0xfe, 0x3c, 0x42, 0x3e`）＋EOJ レコード＋明示 `cancel` 判断応答＋ログアウト時 EOF を検証する。
- `ui/test/native-session-live.ts` で `transform_to: "*HP4"`, `output_mode: "confirm"` の保存プリンターを `openNativePrinter` で開き、以下を検証する:
  - `job.format === 'host_transformed'`, `job.pages === null`, `job.available === true`
  - `GET /api/printers/{handle}/jobs/1/preview` が `404`
  - `GET /api/printers/{handle}/jobs/1/file` が `200` かつ `Uint8Array` が送出バイナリと完全一致
  - `decideNativePrinter(handle, 1, 'cancel')` 後に `judgment === 'cancelled'`・`available === false`・`/file` が `404`
  - `authStore.logout()` 後にハンドル閉鎖・ソケット EOF・ストア状態消去

### 3. 既存機能の無退行検証
- 専用 Xvfb（`DISPLAY=:98`）上で `.aidev/config.yml` に定義された `aidev smoke`（19 本、`20261210-native-vue-multiprotocol-printer/test-result.md` 実績）を実行し全件通過を確認する。
- 既存 SCS プリンターの実 WebView 経路（`scripts/terminal-webview-smoke.py --printer --printer-download-only`）および再利用 Vue の全 Bun テスト（`PATH=/no-node-runtime <Bun> test ui/test/`、11 ファイル 44 本、`20261210-native-vue-multiprotocol-printer/test-result.md` 実績）に退行がないことを確認する。

### 4. 進捗台帳の更新（`docs/migration/progress.json` / `docs/migration/progress.md`）
- `docs/migration/policy.md` に従い、変更前に現在の `progress.json` を `previous_snapshot` として保存し、`T13.printer-hpt-linux` を `accepted` に更新する（`implementation`・`integration`・`review` に本 work の証跡をリンク）。
- `python3 scripts/migration-progress.py --write` → `--check` → `python3 -I scripts/tests/test_migration_progress.py` を通す。
- `T13.printer-hpt-windows` や未検証の他経路は一切変更しない。

## AC と設計の対応
- AC1: 変更設計 1（`scripts/terminal-webview-smoke.py` の `--printer --printer-hpt`、`printer_hpt_host`、`verify_printer_hpt`、2 回連続実行、`ts5250-report-1.prn` バイト一致・非プレビュー・ダウンロード時 EOJ 判断応答未送信）
- AC2: 変更設計 1（`verify_printer_hpt` における 1 件目 `written`・2 件目 `cancel`・`#terminal-close` による DOM 消去および `/file` HTTP `404`・`#account-signout` によるセッション失効確認）
- AC3: 変更設計 2（`scripts/native-vue-client-smoke.py` + `ui/test/native-session-live.ts` における再利用 Vue HPT 実 HTTP 検証）
- AC4: 変更設計 3（既存 `aidev smoke` 19 本・SCS `--printer --printer-download-only`・Vue 44 本テストの無退行確認）
- AC5: 変更設計 4（`docs/migration/progress.json` の前回スナップショット保存＋`T13.printer-hpt-linux` のみ更新＋`migration-progress.py --write/--check`＋`test_migration_progress.py`）
