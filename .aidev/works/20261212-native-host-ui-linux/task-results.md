# Task Results — `20261212-native-host-ui-linux`

## T1: `native/host-api.ts`・`hostCredentials.ts`・`HostCredentialBar.vue` と単体試験
- **変更ファイル**: `ui/src/native/host-api.ts`, `ui/src/stores/hostCredentials.ts`, `ui/src/components/HostCredentialBar.vue`, `ui/test/native-host-api.test.ts`
- **検証**:
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/native-host-api.test.ts`: 6 pass, 0 fail (31 assertions)
  - 独立 T1 `taskcheck` (`f46c8b03-a4f7-43b3-acb5-8edd69c5c629`): `VERDICT: PASS` (`MUST: 0 / SHOULD: 3 / NIT: 4`)。全 3 件の SHOULD（不正 base64 保護、`+`/`%` UTF-8 誤判定修正、`response.json()` 中の `AbortError` 判定）と `listObjects.library` 必須化・切断 `0x2B` 処理も反映し再テスト通過。
- **進捗台帳への影響**: 既存 Vue 5 ペイン結線・WebView 結合試験未完了のため `docs/migration/progress.json` 未変更。
