# Research: 20261213-native-ime-windows

## 実環境観測（Windows 11 x86_64）
- **ビルド済みバイナリ**: `%TEMP%\rs5250-win-target\debug\ts5250-desktop.exe`（34,572,800 bytes、未改造 Tauri / WebView2）。
- **既存 Vue 資産**: `ui/dist/`（`ui/src/components/ScreenGrid.vue` 含む、Linux IME 修正反映済み）。
- **実 OS 日本語 IME**:
  - `GetKeyboardLayoutList`: `['0x4110411']`（`ja-JP` Microsoft IME、`ImmIsIME(0x4110411) == 1`）。
  - `GetForegroundWindow()` が有効な対話デスクトップ上で動作し、`ImmGetDefaultIMEWnd(hwnd)` + `WM_IME_CONTROL (0x0283)` の `IMC_GETOPENSTATUS (0x0005)` / `IMC_SETOPENSTATUS (0x0006)` / `IMC_GETCONVERSIONMODE (0x0001)` / `IMC_SETCONVERSIONMODE (0x0002)`（ひらがなローマ字 `0x19` = `NATIVE | FULLSHAPE | ROMAN`）で IME の ON/OFF と変換モードを確実に確認・制御可能。
- **既存 Linux IME スモーク（`scripts/ime-linux-smoke.py`）との対称性**:
  - 合成 CCSID 939 TN5250 ホストの 3 フィールド構成（Field 0: 行跨ぎ DBCS-Open、Field 1: 単一行 DBCS-Open 初期 `"あいう"`、Field 2: 単一行 DBCS-Open 初期 `"あいう"`）と厳密な IBM939 SO/SI バイト照合をそのまま Windows 11 実機 WebView2 + Microsoft IME へ適用できる。
  - Windows の安全終了は `CREATE_NEW_PROCESS_GROUP` + `CTRL_BREAK_EVENT`（exit 0）を使用する（`scripts/save-dialog-windows-smoke.py` と同一）。
