# Task Results — `20261212-native-host-ui-linux`

## T1: `native/host-api.ts`・`hostCredentials.ts`・`HostCredentialBar.vue` と単体試験
- **変更ファイル**: `ui/src/native/host-api.ts`, `ui/src/stores/hostCredentials.ts`, `ui/src/components/HostCredentialBar.vue`, `ui/test/native-host-api.test.ts`
- **検証**:
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/native-host-api.test.ts`: 6 pass, 0 fail (31 assertions)
  - 独立 T1 `taskcheck` (`f46c8b03-a4f7-43b3-acb5-8edd69c5c629`): `VERDICT: PASS` (`MUST: 0 / SHOULD: 3 / NIT: 4`)。全 3 件の SHOULD（不正 base64 保護、`+`/`%` UTF-8 誤判定修正、`response.json()` 中の `AbortError` 判定）と `listObjects.library` 必須化・切断 `0x2B` 処理も反映し再テスト通過。
- **進捗台帳への影響**: 既存 Vue 5 ペイン結線・WebView 結合試験未完了のため `docs/migration/progress.json` 未変更。

## T2: 既存 Vue 5 ペインの `/api/host/*` 最小結線と Node なしビルド・型検査
- **変更ファイル**: `ui/src/components/LauncherPane.vue`, `ui/src/components/HostListPane.vue`, `ui/src/components/SqlPane.vue`, `ui/src/sqlColumns.ts`, `ui/src/components/IfsPane.vue`, `ui/src/ifsApi.ts`, `ui/src/composables/useIfsTree.ts`, `ui/src/composables/usePreview.ts`, `ui/src/components/SpoolPane.vue`, `ui/src/components/CommandPane.vue`, `ui/src/components/HostCredentialBar.vue`, `ui/src/native/host-api.ts`, `ui/provenance.json`, `ui/README.md`
- **検証**:
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts`: 公式 `vue-tsc`（0 errors）+ Vite production build（285 modules transformed, 2.70s）成功。
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/native-host-api.test.ts ui/test/native-api.test.ts ui/test/native-auth.test.ts`: 19 pass, 0 fail (94 assertions)。
- **進捗台帳への影響**: T3 の Linux 実 WebView 結合検証未完了のため `docs/migration/progress.json` 未変更。

## T3: Linux 実 WebView 結合検証・既存 Vue 比較・独立 `cross` 点検
- **変更ファイル**: `scripts/host-ui-webview-smoke.py`, `ui/src/native/host-api.ts`（`doFetch = this.fetcher` WebKitGTK 非束縛呼出修正）, `ui/src/components/SqlPane.vue`（匿名列 `COL_1` 補完）, `ui/src/components/IfsPane.vue`（未結線書込系ボタンの全面 `disabled` 化）, `ui/test/native-host-api.test.ts`, `ui/provenance.json`
- **検証**:
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts`: 公式 `vue-tsc` 0 errors + Vite 285 modules 成功
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/native-host-api.test.ts`: 6 pass, 0 fail (32 assertions)
  - `DISPLAY=:98 /usr/bin/python3 scripts/host-ui-webview-smoke.py`（専用 Xvfb `:98` `1280x800x24`、実 WebKitGTK 4.1、Node なし `ts5250-server`＋未改変 `ui/dist/`）:
    `{"ok": true, "webview": "webkit2gtk-4.1", "display": ":98", "node_free_server": true, "panes_verified": ["HostListPane", "SqlPane", "IfsPane", "SpoolPane", "CommandPane"], "tls_fail_closed_409": true, "logout_cleanup": true, "legacy_url_hits": 0}`
  - `DISPLAY=:98 aidev smoke`: `smoke: pass (exit 0, 19 本)`
  - 独立 `cross` taskcheck（`ef42ac81-33c6-4557-9064-c1cb1a58d29f`）: 初回 `FAIL` → 全 5 件解消後 `VERDICT: PASS` (`MUST: 0 / SHOULD: 0 / NIT: 0`)
- **既存 Vue との比較（機能・操作・状態遷移・外観）**:
  - **再利用維持**: `LauncherPane` / `PanePool` / `HostListPane` / `SqlPane`（結果表・CSV 出力含む）/ `IfsPane`（ツリー・一覧・プレビュー）/ `SpoolPane`（一覧・`ReportText` 論理ページ表示）/ `CommandPane`（結果表示）の既存構造・スタイル・タブ保持を維持。
  - **変更**: 現行 Rust `/api/host/*` が各要求で資格情報を明示要求するため、5 ペイン上部に共通 `HostCredentialBar.vue`（メモリ内限定・`type="password"`・共有システム限定保存資格情報トグル・消去・中断）を追加。`CommandPane.vue` には直接 CL コマンド文字列実行欄を追加。
  - **明示抑止（欠落・未結線）**: ジョブ保留/解放/終了・オブジェクト削除（`/api/host/action`）、SQL 暖機/カーソル継続/Visual Explain/索引作成/列補完自動 SQL、IFS 書込/削除/フォルダ作成/アップロード/リネーム/ダウンロード/ZIP/limits 自動取得、スプール PDF/HTML ダウンロード、CL テンプレート取得/組立は旧 URL へ送らず `disabled` 化・`MSG_NATIVE_UNAVAILABLE` で抑止。
  - **未確認範囲**: 通常配信先 `web/` への切替、外観のピクセル比較、Windows x86_64 環境（`T13.host-ui-windows`）、実 IBM i 実機接続は未確認。
