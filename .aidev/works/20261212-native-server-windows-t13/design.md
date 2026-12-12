# Design — `20261212-native-server-windows-t13`

## 1. `auto_pdf` Windows ソケット整合（AC1）
- `crates/server/tests/auto_pdf.rs` の `accept_peer()` で `listener.accept()` 成功直後に `stream.set_nonblocking(false).unwrap()` を呼ぶ。
- これにより Windows Winsock の非ブロッキング属性継承による `WSAEWOULDBLOCK` を解消し、Linux 側の挙動を変えずに `auto_pdf` 全 2 試験を通過させる。

## 2. `tui` Windows シグナル終了整合・警告解消（AC2）
- `crates/server/tests/tui.rs` の `tui_shutdown_on_sigterm_eof_and_broken_pipe` で:
  - `#[cfg(windows)]` では `CommandExt::creation_flags(CREATE_NEW_PROCESS_GROUP)` で `ts5250-server tui` を起動し、`Mode::Sigterm` 時に `GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, child.id())` を送信して `ctrlc` ハンドラ経由のクリーン終了（終了コード 0）を検証する。
  - `#[cfg(unix)]` は既存の `/bin/kill -TERM` を維持する。
- `crates/server/src/tui.rs` で Unix 専用の `IsTerminal`, `Command`, `Stdio` および `RawTermGuard.saved` を `#[cfg(unix)]` に限定し、Windows ビルド警告を 0 にする。

## 3. Windows ネイティブ OS 自動印刷実装（`crates/server/src/printer/os_print.rs` + `crates/server/tests/auto_print_windows.rs`）（AC3）
- `os_print.rs` のプラットフォーム分岐を `#[cfg(target_os = "linux")]`（既存 `lp`）、`#[cfg(target_os = "windows")]`（新規 Win32 `winspool.drv`）、`#[cfg(not(any(target_os = "linux", target_os = "windows")))]`（`UnsupportedPlatform`）の 3 分岐にする。
- Windows 側では内部トレイト `WindowsSpooler` を定義し、本番実装 `Win32Spooler` が `#[link(name = "winspool")]` 経由で以下を呼び出す:
  - `open(&self, printer: &str)` → `OpenPrinterW`（UTF-16 NUL 終端）
  - `start_doc(&self, handle, doc_name: &str, datatype: &str)` → `StartDocPrinterW`（level 1, `DOC_INFO_1W`, `pOutputFile = NULL`, `pDatatype = "RAW"`, PDF は `doc_name = "rs5250-report.pdf"`, RAW は `"rs5250-report.prn"`）
  - `start_page(&self, handle)` → `StartPagePrinter`
  - `write(&self, handle, chunk: &[u8]) -> Result<usize, OsPrintError>` → `WritePrinter`
  - `end_page(&self, handle)` → `EndPagePrinter`
  - `end_doc(&self, handle)` → `EndDocPrinter`
  - `abort(&self, handle)` → `AbortPrinter`
  - `close(&self, handle)` → `ClosePrinter`（RAII ガード `SpoolHandleGuard` の `Drop` で必ず実行）
- 共通ディスパッチ関数 `dispatch_with_spooler(spooler, printer, bytes, doc_name, cancelled, timeout)`:
  1. `cancelled` 検査、`validate_printer_name(printer)` 検証、`bytes.is_empty()` 拒否。
  2. `spooler.open(printer)` でハンドル取得し `SpoolHandleGuard` に収容。
  3. `start_doc(handle, doc_name, "RAW")` → `start_page(handle)`。失敗時は `abort` してエラー返却。
  4. 64 KiB 上限チャンクでループ書込み。各チャンク前後で `cancelled.load(Ordering::Acquire)` と `started.elapsed() >= timeout` を検査し、該当時は `abort` して `Cancelled` / `TimedOut` を返す。`write` が 0 バイトまたはエラーを返した場合も `abort` して `WriteFailed` を返す。
  5. 全バイト完了後、`end_page(handle)` → `end_doc(handle)`。成功時のみ `Ok(())`、`Drop` で `close(handle)`。
- 単体試験（`#[cfg(all(test, target_os = "windows"))]`）:
  - `MockSpooler` で PDF / RAW それぞれの正常完了（呼出順 `open -> start_doc(doc_name, "RAW") -> start_page -> write* -> end_page -> end_doc -> close` と全バイト一致）、複数チャンク書込み、不正プリンター名・空ペイロード拒否、書込み失敗時 `abort` + `close`、取消時 `abort` + `close`、期限切れ時 `abort` + `close` を検証。
  - 実 `Win32Spooler` で存在しないプリンター名（`"rs5250-nonexistent-printer-0000"`）に対し `OpenPrinterW` が fail-closed（`Err(OsPrintError::OpenPrinterFailed)`）で失敗することを検証（実プリンターへは一切出力しない）。
- Windows 結合試験（`crates/server/tests/auto_print_windows.rs`, `#![cfg(target_os = "windows")]`）:
  - 管理者による `auto_print_printer` ポリシー設定と非管理者の更新拒否・不正プリンター名拒否。
  - 存在しない Windows プリンター名での `auto_print` 実行時に実 `winspool.drv` が fail-closed 失敗し、ジョブが `failed` となり早期 EOJ ACK をホストへ送らず、セッションが健全に維持されること。
  - `auto_pdf` + `auto_print` 併用時に `auto_pdf` が失敗した場合、OS 印刷へ進まず短絡失敗すること。

## 4. 両 OS 検証・証跡・台帳更新（AC4, AC5）
- native Windows MSVC で `cargo.exe test -j 4 -p ts5250-server --lib --test auto_pdf --test tui --test auto_print_windows --offline --locked --target-dir "%TEMP%\rs5250-win-target"`（警告 0・全通過）を実行。
- Linux で `cargo test -j 2 -p ts5250-server --offline --locked` および `DISPLAY=:98 aidev smoke` を実行し非回帰を確認。
- 証跡を `task-results.md` / `test-result.md` へ記録し、独立最終レビュー承認後に前回スナップショット `docs/migration/snapshots/before-20261212-server-windows-t13.json` を保存して `docs/migration/progress.json` の `T13.auto-pdf-windows`, `T13.cli-tui-windows`, `T13.auto-print-windows` を受入済みへ更新し、`migration-progress.py --write`/`--check` と `test_migration_progress.py` を通過させる。

## 5. 要件（AC）との対応
- AC1 → 1 節（`auto_pdf.rs` Windows `set_nonblocking(false)`）
- AC2 → 2 節（`tui.rs` Windows `CTRL_BREAK_EVENT` + 警告解消）
- AC3 → 3 節（`os_print.rs` Win32 `winspool.drv` + 単体試験 + `auto_print_windows.rs`）
- AC4 → 4 節（両 OS 試験 + 警告 0 + `aidev smoke`）
- AC5 → 4 節（証跡・独立最終レビュー・スナップショット・`progress.json` 更新）
