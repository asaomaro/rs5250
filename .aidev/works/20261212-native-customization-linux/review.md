# Review — `20261212-native-customization-linux`

- **独立最終レビュアー**: `2221a1dc-e043-46fa-920d-c4fbff3021c1`（Independent Final Customization Reviewer, `research`）
- **対象 HEAD**: `d25abe153d6e883762a0b5b1e7c549d4c88d538c` (`feature/native-customization-linux`)
- **判定**: `VERDICT: APPROVED` (`MUST: 0 / SHOULD: 0 / NIT: 1`)

## タスク点検ログ
- T1 (`952e4c5b-3aa6-45f7-8fbb-b35e5f322b11`, `PASS`, SHOULD 1): `SecretFieldValue` に `Drop` 時の `zeroize()` を追加し再テスト通過。
- cross (`14de4d57-8acd-4ae9-9d5b-9c38227a1860`, `PASS`, MUST 0 / SHOULD 0 / NIT 1): T1/T2 間のスキーマ・エラーコード・認証境界・既存 Vue 再利用・E2E スモークを検証通過。

## 確認結果
- **AC1**: `GET/PUT /api/settings/appearance` の認可・範囲検証・省略時保全・再起動永続化、`useTheme.ts` のサーバー同期、`DesignMenu.vue` 無改造再利用を確認。
- **AC2**: `KeybindingsPanel.vue`・`stores/keybindings.ts` 無改造再利用、カスタム割当・`macro:<id>` 割当・リロード保持・端末発火を確認。
- **AC3**: `/api/macros` CRUD の認可・所有者分離・AEAD 暗号化・`Zeroize`/`Zeroizing`・平文非露出・鍵なし 409 `MISSING_KEY` fail-closed・`macrosStore` 認証切替同期クリアを確認。
- **AC4**: ネイティブ TN5250 記録（`recordSend`）と `POST /api/terminals/{handle}/macro-step` サーバー内復号差し込み、`readOnly`/`mismatch`/他ユーザー/不存在/重複範囲拒否を確認。
- **AC5**: Node 非依存ビルド（`bun ui/build.ts`）・Rust 139 テスト・Bun 53 テスト・実 Linux WebKitGTK 4.1 結合試験・`DISPLAY=:98 aidev smoke` (19 本)・既存 Vue との差分および未検証範囲の明記を確認。
- **NIT-1**: Test 3 の他ユーザー `macroId` 自端末参照ケース（Test 2 の `resolve_macro` 分離と `personal_scope` で構造的に担保済み・非ブロッキング）。
