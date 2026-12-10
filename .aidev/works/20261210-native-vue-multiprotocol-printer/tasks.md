# タスク: 既存VueからTN3270・VT・5250プリンターをnative経路で操作する

## 方針・順序
設定 CRUD・TN3270/VT 結線・5250 プリンター結線・結合比較検証の 4 タスクで直列に実装・検証・独立点検・commit/push する。12月4日規約に従い、公開状態・認可・ハンドル所有を変える T1〜T3 は taskcheck を行い、試験追加・文書同期の T4 は全タスク横断の `cross` と最終 `review` で点検する。

## 実装タスク
- [x] T1: `systems.ts` と `ConfigCard.vue` で TN3270・VT・5250 プリンターの基本設定 CRUD を `/api/settings` へ結線し、未結線設定（監視・自動印刷・信頼設定）の抑止と scope 認可を維持する。
      対象: `ui/src/stores/systems.ts`, `ui/src/components/ConfigCard.vue`, `ui/test/native-systems.test.ts`, `ui/provenance.json`
      依存: なし
      AC: AC1, AC2
- [x] T2: TN3270・VT の `VersionedFrame` 投影（`ui/src/native/frame.ts`）とクライアント/入力結線（`api.ts`, `terminal-client.ts`, `vue-session.ts`, `openConfigured.ts`, `session-controller.ts`, `VtPane.vue`）を実装し、非表示セル秘匿・`input_version`/`version` 区別・409 非切断・閉鎖/ログアウト破棄を単体検証する。
      対象: `ui/src/native/{api.ts,frame.ts,terminal-client.ts,vue-session.ts}`, `ui/src/composables/openConfigured.ts`, `ui/src/session-controller.ts`, `ui/src/components/VtPane.vue`, `ui/test/{native-frame.test.ts,native-terminal-client.test.ts}`, `ui/provenance.json`
      依存: T1
      AC: AC1, AC2, AC3, AC-I1, AC-I2, AC-I3, AC-I4
- [x] T3: 5250 プリンターの native クライアント（`api.ts`, `printer-client.ts`, `vue-session.ts`, `openConfigured.ts`, `sessions.ts`）と元 `PrinterPane.vue` の SCS プレビュー・ファイル取得・明示 EOJ 判断・切断/ログアウト時消去を結線し、単体検証する。
      対象: `ui/src/native/{api.ts,printer-client.ts,vue-session.ts}`, `ui/src/composables/openConfigured.ts`, `ui/src/stores/sessions.ts`, `ui/src/components/PrinterPane.vue`, `ui/test/native-printer-client.test.ts`, `ui/provenance.json`
      依存: T2
      AC: AC1, AC2, AC4, AC-I1, AC-I2, AC-I4
- [x] T4: 実 HTTP 合成対向（3270/VT/5250 プリンター＋既存 5250 回帰）・Linux 実 WebView（`ui/dist`）・provenance/Node なしビルド・進捗非加点と README 同期を完了する。
      対象: `scripts/native-vue-client-smoke.py`, `ui/test/native-session-live.ts`, `ui/test/native-provenance.test.ts`, `README.md`, `ui/README.md`
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5, AC-I1, AC-I2, AC-I3, AC-I4

## 変更と検証の対応
- T1: `bun test ui/test/native-systems.test.ts` + 公式 Vue 型検査（`ui/typecheck.ts`）
- T2: `bun test ui/test/native-frame.test.ts ui/test/native-terminal-client.test.ts` + 公式 Vue 型検査
- T3: `bun test ui/test/native-printer-client.test.ts` + 公式 Vue 型検査 + Vite ビルド（`ui/build.ts`）
- T4: 全 Bun テスト + `PATH=/no-node-runtime <Bun> ui/build.ts`（公式 Vue 型検査・Node なし Vite ビルド）+ `native-vue-client-smoke.py`（実 HTTP/合成対向）+ `terminal-webview-smoke.py --vue`（Linux WebKitGTK + Xvfb）+ `migration-progress.py --check`
