# Decisions — `20261212-native-vue-windows-ui`

## D1: 既存 Linux Vue 結合検証スクリプトのテスト本体をそのまま Windows Edge CDP で実行する
- `scripts/customization-webview-smoke.py` と `scripts/host-ui-webview-smoke.py` のテスト本体・合成ピア・Vue アサーションを複製せず、ブラウザドライバ層のみ `sys.platform == "win32"` で Microsoft Edge Headless CDP（標準ライブラリ RFC 6455 WebSocket）へ切り替える。
- 既存 Vue.js ビルド資産 `ui/dist/` をそのまま配信・検証し、新規 UI の再発明は行わない。
