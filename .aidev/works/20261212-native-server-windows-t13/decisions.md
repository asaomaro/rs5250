# Decisions — `20261212-native-server-windows-t13`

## D1: Windows OS 自動印刷は外部コマンドではなく Win32 `winspool.drv` を直接呼び出す
- `print.exe` はローカル Windows プリンターキュー名（例: 共有名のないローカルキュー）を安定して扱えず、また PowerShell サブプロセス起動は遅延とコマンド引数の複雑さを招く。
- `winspool.drv`（MSVC 標準 `winspool.lib`）の `OpenPrinterW` / `StartDocPrinterW` / `StartPagePrinter` / `WritePrinter` / `EndPagePrinter` / `EndDocPrinter` / `AbortPrinter` / `ClosePrinter` を直接呼ぶことで、外部プロセス・一時ファイル・Node.js 依存をすべて排除し、チャンク境界での取消・期限切れおよび RAII クローズを保証する。

## D2: `validate_printer_name` の厳格な許可文字集合を両 OS で共通維持する
- 既存の `validate_printer_name`（1..=128 文字、先頭 `-` 禁止、ASCII 英数字と `.`, `_`, `@`, `-`）を Linux / Windows で共有し、設定 API 境界の一貫性を保つ。
