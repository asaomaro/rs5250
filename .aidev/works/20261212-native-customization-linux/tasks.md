# Tasks: 20261212-native-customization-linux

## 方針・順序
T1（Rust サーバーの外観 API `/api/settings/appearance`、マクロ CRUD `/api/macros`、ネイティブ TN5250 マクロ再生ステップ `POST /api/terminals/{handle}/macro-step`、結合試験 `crates/server/tests/customization.rs`、T1 独立 `taskcheck`）、T2（既存 Vue UI の最小結線 `useTheme.ts`・`stores/macros.ts`・`native/draft.ts`・`session-controller.ts`・`provenance.json`、Node なしビルド `bun ui/build.ts`、Bun 試験 `ui/test/native-customization.test.ts`、実 Linux WebKitGTK 4.1 結合試験 `scripts/customization-webview-smoke.py`、`DISPLAY=:98 aidev smoke`、独立 `cross` 点検）、T3（独立最終 `review` 後に前回スナップショット保存と `T13.customization-linux` 進捗台帳更新）の 3 タスクで直列に実装・検証・commit/push する。

## 実装タスク
- [x] T1: `SettingsStore::has_key()`、`ApiError` の `InvalidAppearance`/`MissingKey`/`StorageLimit` マッピング、`GET/PUT /api/settings/appearance`、`GET/POST/PUT/DELETE /api/macros`、`POST /api/terminals/{handle}/macro-step` を実装し、結合試験 `crates/server/tests/customization.rs` と `cargo test -j 2 -p ts5250-server --offline --locked`、T1 独立 `taskcheck` を完了する。
      対象: `crates/server/src/settings/store.rs`, `crates/server/src/application/mod.rs`, `crates/server/src/application/settings.rs`, `crates/server/src/application/macros.rs`, `crates/server/src/application/terminals.rs`, `crates/server/src/terminal/input.rs`, `crates/server/tests/customization.rs`
      依存: なし
      AC: AC1, AC3, AC4
- [x] T2: 既存 Vue UI（`useTheme.ts`・`stores/macros.ts`・`native/draft.ts`・`session-controller.ts`）を最小結線し、`ui/provenance.json` を同期、`PATH=/no-node-runtime bun ui/build.ts`・`ui/test/native-customization.test.ts`・Linux 実 WebKitGTK 4.1 結合試験 `scripts/customization-webview-smoke.py`・`DISPLAY=:98 aidev smoke`・独立 `cross` 点検を完了する。
      対象: `ui/src/composables/useTheme.ts`, `ui/src/stores/macros.ts`, `ui/src/native/draft.ts`, `ui/src/session-controller.ts`, `ui/provenance.json`, `ui/test/native-customization.test.ts`, `scripts/customization-webview-smoke.py`
      依存: T1
      AC: AC1, AC2, AC3, AC4, AC5
- [ ] T3: T1〜T2 の実装・結合検証・独立点検および独立最終 `review` を完了したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T13.customization-linux` のみを受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる。
      対象: `docs/migration/snapshots/before-20261212-customization-linux.json`, `docs/migration/progress.json`, `docs/migration/progress.md`
      依存: T2
      AC: AC5

## 変更と検証の対応
- T1: `cargo fmt -p ts5250-server -- --check` + `cargo test -j 2 -p ts5250-server --offline --locked` + T1 独立 `taskcheck`
- T2: `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts` + `bun test ui/test/native-customization.test.ts` + `DISPLAY=:98 /usr/bin/python3 scripts/customization-webview-smoke.py` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検
- T3: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
