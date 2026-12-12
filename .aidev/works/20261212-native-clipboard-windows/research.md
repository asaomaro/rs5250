# Research — `20261212-native-clipboard-windows`

## 1. 既存 Vue.js `VtPane.vue` と native VT paste 契約
- `ui/src/components/VtPane.vue:339` は `@paste="onPaste"` を持ち、DOM `ClipboardEvent` の `clipboardData.getData('text/plain')` を `send({ paste: text })` へ渡す。
- `ui/src/session-controller.ts:189` は `{ paste: text }` を Rust サーバーの `/api/terminals/{handle}/input` 契約 `{ version, action: { type: "paste", text } }` へ送出し、サーバー側 `crates/vt` が bracketed paste モード（ホストが `ESC[?2004h` を送出済みの場合）で `ESC[200~` + 本文 + `ESC[201~` をホストへ送信する。
- 予約キー（矢印キー・`Enter` 等）は `VtPane.vue` の `@keydown` から `{ type: "key", key: ... }` として送出され、VT エスケープ列（例: `ArrowUp` → `ESC[A`、`Enter` → `\r`）としてホストへ届く。

## 2. Win32 実 OS クリップボード操作と WebView2 実貼付け経路
- Win32 `user32.dll` / `kernel32.dll` の `OpenClipboard`・`EmptyClipboard`・`GlobalAlloc(GMEM_MOVEABLE, ...)`・`GlobalLock`/`GlobalUnlock`・`SetClipboardData(CF_UNICODETEXT=13, hmem)`・`GetClipboardData(CF_UNICODETEXT=13)`・`CloseClipboard` は Python 3 標準ライブラリ `ctypes` のみで安全に呼び出せる（既存のクリップボード文字列は退避し、`finally` で必ず復元する）。
- `ts5250-desktop.exe --web-root ui\dist` を `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>` で起動し、実 WebView2 内の `VtPane` へフォーカスを当てた状態で CDP `Input.dispatchKeyEvent(type="rawKeyDown", key="v", code="KeyV", windowsVirtualKeyCode=86, modifiers=2, commands=["paste"])` を送ると、Chromium/WebView2 が**合成 `ClipboardEvent` ではなく Win32 実 OS クリップボードを直接読み取って**DOM `paste` イベントを発火する。
- 確認のため、JS 側へテスト文字列を一切渡さず、Win32 実 OS クリップボードのみへ一意文字列（例: `WinClip-2026-PasteOK`）を書き込み、合成 VT ホストが `ESC[200~WinClip-2026-PasteOKESC[201~` を受信することで実 OS クリップボード経由であることを証明する。
