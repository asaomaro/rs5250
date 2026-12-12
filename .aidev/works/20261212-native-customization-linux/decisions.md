# Decisions — `20261212-native-customization-linux`

- **D1（外観の永続化境界）**: `Theme`（`system`/`light`/`dark`）と `font_points`（`8..=48`）は既存 `SettingsStore::appearance` / `set_appearance` へ `/api/settings/appearance` 経由でサーバー永続化する。`PUT` で `font_points` を省略した場合は既存値を保全し、`DesignMenu.vue` から `font_points` を上書き破壊しない。`skin` と `showTabSystemName` は既存 Vue の通り `localStorage` に保持する。
- **D2（マクロ暗号化と鍵なし fail-closed）**: 既存 `SettingsStore::save_macro` は全マクロを AEAD 暗号化保存するため、`--state-key` 未設定時は `canStoreSecrets: false` とし、`POST /api/macros` は `409 Conflict` (`missing_key`) で fail-closed とする（平文保存経路を追加しない）。この既存 Node Vue との意図的差分は受入比較へ明記する。
- **D3（秘密のサーバー内差し込み）**: 再生時は `POST /api/terminals/{handle}/macro-step` を新設し、端末ハンドル所有者とマクロ所有者の双方をサーバーで検証したうえで `SettingsStore::resolve_macro` により復号して `Action::CommitDraft` へ組み立てる。平文秘密をブラウザーへ返さない。
- **D4（既存 Vue 編集ロジックの非重複）**: `ui/src/native/draft.ts` から単一欄変換ヘルパーを切り出し、`nativeDraft` と `sendNativeMacroStep` で共有する。
