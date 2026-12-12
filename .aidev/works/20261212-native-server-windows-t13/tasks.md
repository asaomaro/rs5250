# Tasks — `20261212-native-server-windows-t13`

- [x] T1: `crates/server/tests/auto_pdf.rs` の Windows ソケット非ブロッキング継承修正、`crates/server/tests/tui.rs` の Windows `CTRL_BREAK_EVENT` クリーン終了対応、`crates/server/src/tui.rs` の Windows 警告解消を実装する
      AC: AC1, AC2
- [x] T2: `crates/server/src/printer/os_print.rs` へ Windows ネイティブ Win32 `winspool.drv` 自動印刷実装と単体試験を追加し、`crates/server/tests/auto_print_windows.rs` 結合試験を実装して Windows / Linux 両 OS で検証する
      AC: AC3, AC4, AC5
