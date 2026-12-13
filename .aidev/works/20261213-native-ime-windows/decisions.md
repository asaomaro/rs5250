# Decisions: 20261213-native-ime-windows

## D1: Windows 11 実 OS Microsoft 日本語 IME (`0x4110411`) と `SendInput` で既存 Vue UI (`ui/dist/`) を検証する
- **判断**: `scripts/ime-windows-smoke.py` は Windows 11 上で未改造 `ts5250-desktop.exe --web-root ui/dist`（Node.js 非依存 PATH）を起動し、`SetForegroundWindow` + `ImmGetDefaultIMEWnd` / `WM_IME_CONTROL`（`IMC_SETOPENSTATUS`, `IMC_SETCONVERSIONMODE=0x19`）+ Win32 `SendInput` の実打鍵で Microsoft IME による変換・確定・取消・上書き・挿入・選択置換を検証する。
- **理由**: JS 合成イベントや WebView2 CDP 擬似 IME ではなく、実 OS の TSF/IMM32 日本語 IME と既存 Vue `ScreenGrid.vue`＋Rust サーバー／TN5250 の一気通貫経路を検証するため。
