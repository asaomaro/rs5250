# Research — `20261212-native-customization-linux`

## 既存資産の直接確認結果
1. **Rust 永続層 (`crates/server/src/settings/{store,state}.rs`)**:
   - `SettingsStore::appearance(&actor, &scope)` / `set_appearance(&actor, &scope, Appearance)` が実装済み（`Theme::{System, Light, Dark}` + `font_points: 8..=48`、`Scope::LocalPersonal` / `Scope::Owned(id)` のみ許可）。
   - `SettingsStore::list_macros` / `save_macro` / `resolve_macro` / `remove_macro` が実装済み。全マクロ本文を `MacroPayload`（上限 `MAX_MACRO_BYTES = 64 KiB`）として所有者＋ID を AAD に含めて AEAD 暗号化し、`personal-state.json` に保存する。`self.key`（`--state-key` / `TS5250_STATE_KEY`）がない場合は `SettingsError::MissingKey` で fail-closed。
   - 現状 `application/settings.rs` には `/settings` と `/settings/sessions/{id}` 等のみがあり、`/settings/appearance` と `/macros` の HTTP ルートは未公開。
2. **Rust 端末入力層 (`crates/server/src/application/terminals.rs`, `crates/server/src/terminal/input.rs`)**:
   - `POST /api/terminals/{handle}/input` は `find(&api, access, handle)` による `Authority`＋端末所有者検証、`reserve_http()` 容量制御、TN5250 `Action::CommitDraft` (`Draft` + `FieldDraft` + `Completion::Aid`) の生成・投入を持つ。
   - `Draft` は既存 `crates/server/src/terminal/input.rs` の `Action::CommitDraft` で既に TN5250 の欄編集＋カーソル＋AID 送信を単一原子的操作として表現できる。
3. **既存 Vue UI (`ui/src/`)**:
   - `DesignMenu.vue`（外観）・`useTheme.ts`・`useSkin.ts`・`stores/appearance.ts`: 実装済み・`App.vue` 結線済み。現在は `localStorage` のみ（`rs5250.theme`, `rs5250.skin`, `rs5250.appearance`）。
   - `KeybindingsPanel.vue`・`stores/keybindings.ts`・`composables/useKeymap.ts`: 実装済み・`App.vue` 結線済み。`rs5250.keybindings` へ保存し、AID・`view:*`・`local:*`・`macro:*`・`char:*` を解決する。
   - `MacroMenu.vue`・`stores/macros.ts`・`macro-record.ts`・`macro-engine.ts`: 実装済み・`App.vue` 結線済み。`stores/macros.ts` は `/api/macros`（GET/POST/PUT/DELETE）を叩く。
   - **未結線ギャップ（2 点）**:
     1. `ui/src/session-controller.ts:1513` の `sendKey` が `if (s.client.kind === "native")` で早期 return しており、1526 行の `recordSend(...)` を呼んでいない。
     2. `ui/src/session-controller.ts:1562` の `sendKeyWithFields` が `s.client.kind !== "websocket"` を `MSG_NATIVE_UNAVAILABLE` で弾いている。
     3. `ui/src/stores/macros.ts` が `authStore.identity` の変化（ログアウト・ユーザー切替）を監視しておらず、前ユーザーのマクロ一覧がメモリに残り得る。
4. **既存 Vue との意図的差分**:
   - 現行 Rust `SettingsStore::save_macro` は全マクロを AEAD 暗号化保存するため、`--state-key` 未設定時は `canStoreSecrets: false` となり、`prompt`/`skip` マクロを含め保存を fail-closed（409 `missing_key`）で拒否する。旧 Node 版は鍵なしでも非秘密マクロのみ平文 JSON へ保存できたが、Rust 版では平文保存経路を持たない設計を優先する。
