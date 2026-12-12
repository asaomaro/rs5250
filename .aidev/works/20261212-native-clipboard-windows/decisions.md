# Decisions — `20261212-native-clipboard-windows`

## D1: JS へ本文を渡さず Win32 実 OS クリップボード経由のみで貼付けを証明する
- 合成 `ClipboardEvent` ではなく Windows 実 OS クリップボードからの貼付けであることを保証するため、テスト文字列は Win32 `SetClipboardData(CF_UNICODETEXT)` のみへ書き込み、JS コードには一切埋め込まない。
- 既存 Vue.js ビルド資産 `ui/dist/`（`VtPane.vue`）を `ts5250-desktop.exe`（実 WebView2）でそのまま配信し、CDP `commands: ["paste"]` により Chromium/WebView2 が Win32 実 OS クリップボードを読み取る経路を検証する。
