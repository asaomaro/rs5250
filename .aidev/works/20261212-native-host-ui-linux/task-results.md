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
