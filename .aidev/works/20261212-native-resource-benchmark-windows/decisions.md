# Decisions — `20261212-native-resource-benchmark-windows`

## D1: Windows プロセスツリー計測は Win32 `ctypes`（標準ライブラリのみ）で実装
- `psutil` 等の外部依存を追加せず、また PowerShell/WMI サブプロセス起動の計測揺らぎを避けるため、`kernel32` (`CreateToolhelp32Snapshot`, `GetProcessHandleCount`, `GetProcessTimes`) と `psapi` (`GetProcessMemoryInfo`) を Python 標準 `ctypes` から直接呼ぶ。
- メモリ指標は Windows 標準の Private Bytes（`PrivateUsage`）と Working Set（`WorkingSetSize`）の両方を全プロセスツリー合計で記録する。

## D2: 計測対象の画面資産は既存 Vue.js（`ui/dist`）とし、通常終了は `CTRL_BREAK_EVENT` で検証
- 製品画面である既存 Vue.js ビルド資産（`ui/dist`）を既定 `--web-root` とし、`vue-ready` および `vue-ui (role=guest)` 到達を計測する。
- Windows の通常終了は `CREATE_NEW_PROCESS_GROUP` 起動に対する `CTRL_BREAK_EVENT` 送信で `ts5250-desktop.exe` の `ctrlc` ハンドラ → `handle.exit(0)` → `RunEvent::Exit` → 終了コード 0 を検証する。
