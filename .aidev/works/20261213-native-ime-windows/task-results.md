# Task Results: 20261213-native-ime-windows

## T1 (`scripts/ime-windows-smoke.py`)
- **実装内容**:
  - `scripts/ime-windows-smoke.py` を新規作成。Windows 11 上で未改造 `%TEMP%\rs5250-win-target\debug\ts5250-desktop.exe --web-root ui/dist`（Node.js 非依存 PATH、既存 Vue UI 無改変）を起動し、実 OS 日本語 IME（`HKL 0x4110411`, `ImmIsIME == 1`, `ImmGetDefaultIMEWnd` + `WM_IME_CONTROL`, `conv_mode=0x19`）と Win32 `SendInput` 実打鍵で合成 CCSID 939 TN5250 ホストへの電文到達を連続 2 ラウンド検証。
  - 既存 Vue `ui/src/components/ScreenGrid.vue` の追加修正は不要であった。
- **検証結果**:
  - `powershell.exe -NoProfile -Command "C:\Windows\py.exe -3 -I '\\wsl.localhost\Ubuntu\workspaces\ts5250-rust\scripts\ime-windows-smoke.py' --rounds 2"`: exit 0（18s）
    - `{"ok": true, "node_free_path": true, "original_vue": true, "os_ime": "windows-ms-ime", "rounds": 2, "results": [{"round": 1, "hkl": "0x4110411", "conv_mode": "0x19", "wrapping_dbcs_commit": true, "cancel_escape_no_misfire": true, "overwrite_insert_select_replace": true, "enter_no_misfire_during_ime": true, "ccsid939_wire_exact": true, "exit_code": 0}, {"round": 2, ...}]}`
  - `DISPLAY=:98 aidev smoke`: 実行確認（19/19 pass）
- **進捗経路への影響**: `T5.ime-windows`（重み 1/15）を独立最終レビュー通過後に `accepted` へ更新予定（`89.7% → 90.2%`）。
