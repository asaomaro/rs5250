# Task Results — `20261212-native-server-windows-t13`

- 対象 HEAD（分岐元）: `798f3d9`
- 実行環境: native Windows 11 x86_64 MSVC (`cargo 1.100.0`, `%TEMP%\rs5250-win-target`), Linux x86_64 (`cargo test`, `DISPLAY=:98 aidev smoke`)

## T1: `auto_pdf`・`tui` Windows 整合修正および警告解消（AC1, AC2）
- `crates/server/tests/auto_pdf.rs`: `accept_peer()` に `stream.set_nonblocking(false).unwrap()` を追加し、Windows Winsock の非ブロッキング継承による `WSAEWOULDBLOCK` を解消。
- `crates/server/tests/tui.rs`: `Mode::Sigterm` の Windows 側を `CREATE_NEW_PROCESS_GROUP` + `GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid)` に実装（Unix `/bin/kill -TERM` は維持）。
- `crates/server/src/tui.rs`: Unix 専用の `IsTerminal` / `Command` / `Stdio` / `RawTermGuard.saved` を `#[cfg(unix)]` に限定し、Windows ビルド警告を 0 に解消。

## T2: Windows ネイティブ Win32 `winspool.drv` 自動印刷・両 OS 検証（AC3, AC4, AC5）
- `crates/server/src/printer/os_print.rs`:
  - `#[cfg(target_os = "windows")]` に `WindowsSpooler` トレイト、`SpoolHandleGuard`（RAII `ClosePrinter`）、64 KiB チャンク単位で取消・期限切れを検査し異常時に `AbortPrinter` を呼ぶ `dispatch_with_spooler`、および `#[link(name = "winspool")]` による `Win32Spooler`（`OpenPrinterW`, `StartDocPrinterW`, `StartPagePrinter`, `WritePrinter`, `EndPagePrinter`, `EndDocPrinter`, `AbortPrinter`, `ClosePrinter`）を実装。
  - Windows 単体試験 2 件（正常 PDF/RAW 呼出順・チャンク書込み、不正名・空ペイロード・書込み失敗/取消/期限切れ時 `AbortPrinter`+`ClosePrinter`・実 `OpenPrinterW` 存在しないプリンター拒否）を追加。
- `crates/server/tests/auto_print_windows.rs`（`#![cfg(target_os = "windows")]`）:
  - 管理者権限境界・不正プリンター名拒否、存在しない Windows プリンター名に対する実 `winspool.drv` の fail-closed 失敗（`judgment: cancelled`, `auto_print.status: failed`, `available: false`）、および `auto_pdf` 失敗時の短絡を確認する 3 試験を追加。
- Windows MSVC 検証:
  `cargo.exe test -j 4 -p ts5250-server --lib --test auto_pdf --test tui --test auto_print_windows --offline --locked --target-dir "%TEMP%\rs5250-win-target"`
  - 終了コード: `0`（警告 0、lib 65 passed、`auto_pdf` 2 passed、`auto_print_windows` 3 passed、`tui` 4 passed）
- Linux 非回帰検証:
  `cargo test -j 2 -p ts5250-server --offline --locked`
  - 終了コード: `0`（lib 67 passed、`auto_pdf` / `auto_print` / `server` 52 / `tui` 5 全通過）
