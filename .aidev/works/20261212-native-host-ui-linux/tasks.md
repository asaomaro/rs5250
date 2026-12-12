# Tasks: 20261212-native-host-ui-linux

## 方針・順序
T1（`ui/src/native/host-api.ts`・`ui/src/stores/hostCredentials.ts`・`ui/src/components/HostCredentialBar.vue`・ユニット試験 `ui/test/native-host-api.test.ts` + T1 独立 `taskcheck`）、T2（既存 Vue 5 ペイン `HostListPane.vue`・`SqlPane.vue`・`sqlColumns.ts`・`IfsPane.vue`・`ifsApi.ts`・`useIfsTree.ts`・`usePreview.ts`・`SpoolPane.vue`・`CommandPane.vue`・`LauncherPane.vue` の最小結線と旧 URL 通信ゼロ化 + `ui/provenance.json`・`ui/README.md` 更新 + `PATH=/no-node-runtime bun ui/build.ts`）、T3（Linux 実 WebView 結合検証 `scripts/host-ui-webview-smoke.py` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検）、T4（前回スナップショット保存と `T13.host-ui-linux` 進捗台帳更新）の 4 タスクで直列に実装・検証・commit/push する。

## 実装タスク
- [x] T1: `ui/src/native/host-api.ts`、`ui/src/stores/hostCredentials.ts`、`ui/src/components/HostCredentialBar.vue`、および `ui/test/native-host-api.test.ts` を新設し、現行 Rust `/api/host/*` 契約（2 系統エラー解析・共有システム限定 `use_stored_credential` 排他検証・SCS ページ復号・メモリ内限定資格情報保持・`authStore.identity` 変化時の進行中 `AbortController` 中断＋資格情報消去＋ホストタブ閉鎖）を実装・単体検証し、T1 独立 `taskcheck` を完了する。
      対象: `ui/src/native/host-api.ts`, `ui/src/stores/hostCredentials.ts`, `ui/src/components/HostCredentialBar.vue`, `ui/test/native-host-api.test.ts`
      依存: なし
      AC: AC2, AC3, AC4
- [x] T2: 既存 Vue コンポーネント（`LauncherPane.vue`, `HostListPane.vue`, `SqlPane.vue`, `sqlColumns.ts`, `IfsPane.vue`, `ifsApi.ts`, `useIfsTree.ts`, `usePreview.ts`, `SpoolPane.vue`, `CommandPane.vue`）を `native/host-api.ts` と `HostCredentialBar.vue` へ最小結線し、未結線サブ操作および暗黙の旧 URL 自動通信をすべて抑止したうえで、`ui/provenance.json` と `ui/README.md` を更新し、`PATH=/no-node-runtime bun ui/build.ts`（公式 `vue-tsc` + Vite）と全 Bun 試験を通過させる。
      対象: `ui/src/components/LauncherPane.vue`, `ui/src/components/HostListPane.vue`, `ui/src/components/SqlPane.vue`, `ui/src/sqlColumns.ts`, `ui/src/components/IfsPane.vue`, `ui/src/ifsApi.ts`, `ui/src/composables/useIfsTree.ts`, `ui/src/composables/usePreview.ts`, `ui/src/components/SpoolPane.vue`, `ui/src/components/CommandPane.vue`, `ui/provenance.json`, `ui/README.md`
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5
- [x] T3: Linux 実 WebView（WebKitGTK on Xvfb）でビルド済み `ui/dist/` を実 `ts5250-server`＋合成 Hostserver に対して操作する `scripts/host-ui-webview-smoke.py` を追加し、ランチャー 7 入口・未結線抑止・旧 URL 通信ゼロ・5 機能成功描画・資格情報マスク/非永続・TLS fail-closed `409` / 拒否 `422` エラー表示・ログアウト時の資格情報/タブ消去を検証し、`DISPLAY=:98 aidev smoke` と独立 `cross` 点検、および既存 Vue 比較記録を完了する。
      対象: `scripts/host-ui-webview-smoke.py`
      依存: T2
      AC: AC1, AC2, AC3, AC4, AC5
- [x] T4: T1〜T3 の実装・結合検証・独立点検および独立最終 `review` を完了したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T13.host-ui-linux` のみを受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる。
      対象: `docs/migration/snapshots/before-20261212-host-ui-linux.json`, `docs/migration/progress.json`, `docs/migration/progress.md`
      依存: T3
      AC: AC5

## 変更と検証の対応
- T1: `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/native-host-api.test.ts` + T1 独立 `taskcheck`
- T2: `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts` + `bun test ui/test/native-host-api.test.ts ui/test/native-api.test.ts ui/test/native-auth.test.ts`
- T3: `DISPLAY=:98 /usr/bin/python3 scripts/host-ui-webview-smoke.py` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検
- T4: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
