# Research — `20261212-native-server-windows-t13`

## 1. Windows MSVC 実測で判明した既存試験の差分
- `cargo.exe test -p ts5250-server --test auto_pdf`:
  - `crates/server/tests/auto_pdf.rs:185` の `peer.read_exact(&mut greeting)` が Winsock `WSAEWOULDBLOCK` (code 10035) で失敗した。
  - 原因: `accept_peer()` の `TcpListener` が非ブロッキングモードであり、Windows Winsock では `accept()` で得た `TcpStream` が親リスナーの非ブロッキング属性を継承する（Linux はデフォルトでブロッキングになる）。`stream.set_nonblocking(false)` の 1 行追加で解消する。
- `cargo.exe test -p ts5250-server --test tui`:
  - 4 試験中 3 試験（`tui_tn5250_connect_render_mask_input_and_ctrl_q_disconnect`, `tui_cli_help_errors_wrong_kind_and_busy_state`, `tui_tls_fail_closed_and_unreachable_host`）は変更なしで通過。
  - `tui_shutdown_on_sigterm_eof_and_broken_pipe`（`crates/server/tests/tui.rs:527`）のみ `/bin/kill -TERM` を呼んでいたため Windows で `NotFound` となった。Windows では子プロセスを `CREATE_NEW_PROCESS_GROUP` で起動し `GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid)` を送ることで `ts5250-server tui` の `ctrlc` ハンドラを起動してクリーン終了（終了コード 0）できる。
- `crates/server/src/tui.rs`:
  - Windows ビルド時に Unix 専用の `IsTerminal`, `Command`, `Stdio` および `RawTermGuard.saved` に対する未使用警告 2 件が発生していた。`#[cfg(unix)]` へ整理することでゼロ警告になる。

## 2. Windows ネイティブ OS 自動印刷（`winspool.drv`）
- `crates/server/src/printer/os_print.rs` は現在 `#[cfg(target_os = "linux")]` のみ実装され、非 Linux では `OsPrintError::UnsupportedPlatform` を返す。
- Windows 標準システム DLL `winspool.drv` は `#[link(name = "winspool")]`（MSVC の標準 `winspool.lib` に含まれるため外部クレート追加不要）で直接呼び出せる:
  - `OpenPrinterW(pPrinterName, phPrinter, pDefault)`
  - `StartDocPrinterW(hPrinter, 1, pDocInfo)`（`DOC_INFO_1W`: `pDocName`, `pOutputFile = NULL`, `pDatatype = "RAW"`）
  - `StartPagePrinter(hPrinter)`
  - `WritePrinter(hPrinter, pBuf, cbBuf, pcWritten)`（64 KiB 単位の有界チャンクで書込み、チャンク間で `cancelled` と `timeout` を検査）
  - `EndPagePrinter(hPrinter)`, `EndDocPrinter(hPrinter)`
  - 途中失敗・取消・期限切れ時は `AbortPrinter(hPrinter)` を呼び、RAII `Drop` ガードで確実に `ClosePrinter(hPrinter)` を実行する。
- 外部シェルや PowerShell・Node.js を一切起動せず、一時ファイルも作成しないため、コマンドインジェクションや残骸ファイルのリスクを排除できる。
