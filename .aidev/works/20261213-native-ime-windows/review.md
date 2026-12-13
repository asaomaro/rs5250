# Review: 20261213-native-ime-windows (`T5.ime-windows`)

- **独立最終レビュアー**: Independent Final Windows IME Reviewer (`e5a8c58d-2530-41ea-b92b-f2867fff8ba0`)
- **判定**: `APPROVED`（MUST 0 / SHOULD 0 / NIT 3）
- **点検要点**:
  - `scripts/ime-windows-smoke.py`: Windows 11 実 OS 日本語 IME（`HKL 0x4110411`, `ImmIsIME == 1`, `ImmGetDefaultIMEWnd` + `WM_IME_CONTROL`, `conv_mode=0x19`）と Win32 `SendInput` 実打鍵のみで未改造 `ts5250-desktop.exe --web-root ui/dist`（Node.js 非依存 PATH）を駆動。`GetForegroundWindow() == hwnd` と `vue-ui.focused is True` を厳格アサートし、行跨ぎ DBCS 確定・変換取消（Enter/Esc 非誤送信）・上書き・挿入・選択置換・CCSID 939 SO/SI 3 欄厳密照合・`CTRL_BREAK_EVENT` exit 0 を連続 2 ラウンド検証。
  - 既存 Vue UI（`ui/dist/`）を再発明なしでそのまま再利用し、`DISPLAY=:98 aidev smoke` 19/19 pass を維持。
