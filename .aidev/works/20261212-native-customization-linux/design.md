# Design — `20261212-native-customization-linux`

## 1. 方針
- 既存 Vue UI（`DesignMenu.vue`・`KeybindingsPanel.vue`・`MacroMenu.vue`・`stores/{appearance,keybindings,macros}.ts`・`composables/{useTheme,useSkin,useKeymap}.ts`・`macro-{record,engine}.ts`）をそのまま再利用し、新規 UI の再発明を行わない。
- 新規 crate 追加なし（`--offline --locked`）、Node.js 実行依存なし、旧 Node 形式互換・自動移行なし。
- 認証・所有者境界（`Authority` / `Actor` / `Scope`）、`Writes::admit` による停止ドレイン、端末応答の `reserve_http` / `hold_body` / `publish_entry`、および秘密保護（AEAD 暗号化・サーバー内復号・平文非露出）を全エンドポイントで維持する。

## 2. Rust サーバー設計（`crates/server`）

### 2.1 `SettingsStore` 補助と `ApiError` マッピング
- `crates/server/src/settings/store.rs`: `pub fn has_key(&self) -> bool { self.key.is_some() }` を追加する。
- `crates/server/src/application/mod.rs`: `ApiError::from(Error)` に以下を明示マッピングする（`503 Unavailable` へのフォールバックを防ぐ）:
  - `SettingsError::InvalidAppearance` → `ApiError::Invalid`（`400 Bad Request`, `code: "invalid_request"` または明示エラーコード `"invalid_appearance"`）
  - `SettingsError::MissingKey` → `ApiError::Conflict`（`409 Conflict`, `code: "missing_key"` または `ApiError::MissingKey` 新設で `409` / `"missing_key"`）
  - `SettingsError::StorageLimit` → `ApiError::Capacity`（`429 Too Many Requests`）
- 個人スコープ解決（`settings.rs` / `macros.rs` 共通ヘルパー）:
  - `let actor = api.authority.actor(&principal);`
  - `Actor::Local` → `Scope::LocalPersonal`
  - `Actor::Administrator(id) | Actor::User(id)` → `Scope::Owned(id.clone())`（管理者自身の個人外観・マクロも正常に扱える）
- 書込み不変条件: 外観・マクロの全書込みは既存 `settings::write` と同じ経路（`SettingsApi::admit` セマフォ、`api.writes.admit()`、`api.authority.admit(&principal, None)`、`api.authority.publish(...)`）を通し、停止ドレインと権限取消の境界を維持する。

### 2.2 外観 API（`crates/server/src/application/settings.rs`）
既存の `settings::routes` に以下を追加する（`Access::require()` 経由、個人スコープのみ）:
- **`GET /api/settings/appearance`**:
  - `SettingsStore::appearance(&actor, &scope)` を返し、`api.authority.publish(...)` で応答する。
  - `200 OK`: `{ "theme": "system" | "light" | "dark", "font_points": 8..=48 }`
- **`PUT /api/settings/appearance`**:
  - リクエスト（上限 1 KiB、`deny_unknown_fields`）: `{ "theme": "system" | "light" | "dark", "font_points"?: u8 }`（`font_points` 省略時は現在の `font_points` を保全）。
  - `Appearance::new(theme, font_points)` で検証（`8..=48` 範囲外は `400`）。
  - `SettingsStore::set_appearance` で原子的に永続化し、`200 OK` で更新後の `{ "theme", "font_points" }` を返す。

### 2.3 マクロ API（`crates/server/src/application/macros.rs`, `application/mod.rs` へ登録）
- 内部保存フォーマット（`StoredMacro`, JSON バイト列として `MacroPayload` へ格納し `SettingsStore::save_macro` で `(owner, id)` AAD 付き AEAD 暗号化）:
  - `incomplete: bool`
  - `created_at: u64`, `updated_at: u64`（Unix epoch ms）
  - `steps: Vec<StoredMacroStep>`（`screen: { rows, cols, targets: [{ field, row, col, len }] }`, `fields: [{ field, value }]`, `secrets: [{ field, value }]`, `promptFields: Vec<u16>`, `key: String`, `sysReqText: Option<String>`, `cursor: { row, col }`）
- 公開 DTO（`PublicMacro`, `ui/types/server/macro-types.d.ts` と整合・平文 `secrets.value` を絶対に載せない）:
  - `{ id, name, incomplete?, hasSecret, createdAt, updatedAt, steps: [{ screen, fields, secretFields: Vec<u16>, promptFields?, key, sysReqText?, cursor }] }`
- ID 生成: `ring::rand::SystemRandom` で 8 バイト乱数を生成し `m-<16hex>`（`Identifier::new` 検証済み）を採番する。
- エンドポイント（全件 `Access::require()` + 個人スコープ + `SettingsApi` 書込み不変条件、上限 64 KiB）:
  - **`GET /api/macros`**:
    - `has_key() == true`: `list_macros` の各 `MacroSummary` を `resolve_macro` で復号し `PublicMacro` へ射影して `200 OK` `{ macros, canStoreSecrets: true }` を返す。
    - `has_key() == false`: `200 OK` `{ macros: [], canStoreSecrets: false }` を返す。
  - **`POST /api/macros`**:
    - `CreateMacroForm`（`name`, `incomplete`, `steps`）を検証（空名・120 文字超・空ステップ・`MAX_MACRO_BYTES` 超過は `400`）。
    - `has_key() == false` は `409 Conflict`（`missing_key`, fail-closed）。1024 件超過は `429`（`StorageLimit`）。
    - `201 Created`: `{ "macro": PublicMacro }`（平文秘密なし）。
  - **`PUT /api/macros/{id}`**:
    - `{ "name": String }` を検証。`has_key() == false` は `409 Conflict`（`missing_key`）。
    - 対象マクロの既存 `StoredMacro` を `resolve_macro` で読み（他ユーザー・不存在は `404` / `403`）、`updated_at` を更新して新 `Label` で `save_macro` へ上書き保存する。
    - `200 OK`: `{ "macro": PublicMacro }`。
  - **`DELETE /api/macros/{id}`**:
    - `SettingsStore::remove_macro` でメタデータと暗号文を同時削除する（鍵未設定時でも孤児暗号文の削除を許可）。`204 No Content`。

### 2.4 ネイティブ TN5250 マクロ再生ステップ API（`crates/server/src/application/terminals.rs`）
- **`POST /api/terminals/{handle}/macro-step`**:
  - 既存 `terminals::input` と同一の保護経路を通す:
    1. `find(&api, access, handle)` による `Authority` 認証＋端末ハンドル所有者検証（未認証・他ユーザー端末ハンドルは `401`/`403`/`404`）。
    2. `api.terminals.reserve_http()` で HTTP 容量枠を確保。
    3. `entry.protocol() == DisplayProtocol::Tn5250` を確認（非 TN5250 は `400`）。
    4. リクエスト（上限 `MAX_DRAFT_BODY`, `deny_unknown_fields`）:
       ```json
       {
         "version": "<display-version>",
         "aid": "Enter",
         "cursor": 250,
         "fields": [
           { "draft": { "start": 249, "length": 10, "edits": [...] } },
           { "secret": { "start": 329, "length": 10, "macroId": "m-...", "step": 0, "field": 1 } }
         ]
       }
       ```
    5. 各 `secret` 項目について、同一 `actor` の個人スコープで `SettingsStore::resolve_macro(&actor, &scope, &macro_id)` を呼び、`(step, field)` の秘密文字列を取得して `DraftField`（各文字を `Character` として先頭から配置、制御文字または `length` 超過は `400` で拒否、残余は `Null`）へ変換する。`macroId` 不存在・鍵なし・`(step, field)` 不存在は `404`/`409`/`400` で拒否する。
    6. すべての `DraftField` を `start` 昇順に整列して `Action::CommitDraft { fields, cursor, aid }.into_steps()` を生成する（重複・交差する `start`、`length == 0`、範囲外は `into_steps()` が `None` を返し `400` で拒否）。
    7. `entry.enqueue(&api.authority, actor.clone(), &version, SavedAction::Tn5250(steps))` で実行し、`hold_body(reply, permit).await` と `publish_entry(&api, &actor, &entry, reply)` で `Mutation` を返す。
  - `sysReqText` を持つステップはクライアント側で既存の `sendNativeSysReqSubmit(s, sysReqText)` へ分岐する（`fields` が空でない `sysReqText` は異常として再生停止）。
  - 平文秘密はログにもレスポンスにも一切出力しない。

## 3. 既存 Vue UI 結線設計（`ui/src/`）
最小変更のみ行い、`ui/provenance.json` を同期する:
1. **`ui/src/composables/useTheme.ts`**:
   - `syncThemeFromServer()`（`GET /api/settings/appearance`, `credentials: "same-origin"` で `theme` を読み込み適用）と、`setMode(m)` 時の `PUT /api/settings/appearance`（`{ theme: m }`、失敗時も `localStorage` は維持）を追加。
   - `authStore.identity` のウォッチャー（`"unverified"`・`"guest"` を除外）でログイン後・アカウント切替後・ローカル起動後に自動同期する。
2. **`ui/src/stores/macros.ts`**:
   - `authStore.identity` の同期ウォッチャーを追加し、認証境界が変化（ログアウト・ユーザー切替）したら即座に `macros = []`, `canStoreSecrets = false`, `loaded = false` へクリアする。
   - 全 `fetch` に `credentials: "same-origin"` を明示し、`readError` は Rust エラー封筒（`{ error: { code, message } }` / `{ error: string }`）の双方を読む。
3. **`ui/src/native/draft.ts`**:
   - 単一欄変換ヘルパー `buildNativeFieldDraft(view, snapshot, fieldIndex, text, opts)` を切り出し、`nativeDraft` と `sendNativeMacroStep` で共有する。
4. **`ui/src/session-controller.ts`**:
   - `sendKey` 内で `s.client.kind === "native"` かつ TN5250（`s.meta?.terminal !== "3270" && s.meta?.terminal !== "vt"`）かつ `s.nativeView` 有効（かつ `view.sysreq` 時は `sysReqText !== undefined || key === "SysReq"` のみ）の送信直前に `recordSend(sessionId, outKey, cursor ?? s.cursor, sysReqText)` を呼ぶ。
   - `sendKeyWithFields`:
     - 先頭で `if (s.readOnly) { ... return; }` を明示ガードする（再生途中の `readOnly` 反転や直接呼び出しにも対応）。
     - `s.client.kind === "native"` の場合、**同期的に `setBusy(sessionId, true)` を立ててから**非同期 `sendNativeMacroStep(s, key, cursor, fields, sysReqText)` を実行し、`finally` で `setBusy(sessionId, false)` する（`macro-engine.ts` の `waitIdle` 契約を維持）。
     - `sysReqText !== undefined` の場合は `fields.length === 0` なら `sendNativeSysReqSubmit(s, sysReqText)` へ委譲し、そうでなければ再生を停止する。
     - 失敗時は循環 import を避けるため `macro-engine.ts` を import せず、`s.macro` を直接 `idle` / `stopReason: "mismatch"`（または `"error"` 相当）へ遷移させて通知する。

## 4. 検証計画
- **T1（Rust サーバー単体・結合試験）**:
  - `crates/server/tests/customization.rs`:
    1. 外観 `GET/PUT /api/settings/appearance`（ローカル・認証ユーザー別分離・管理者自身の個人外観・範囲外 `font_points` 400・`font_points` 省略時の既存値保全・サーバー再起動後の永続化）。
    2. マクロ CRUD `GET/POST/PUT/DELETE /api/macros`（鍵あり暗号化保存・`personal-state.json` とレスポンスに平文秘密なし・改名後の秘密保持・削除・他ユーザー拒否・鍵なし 409 fail-closed）。
    3. `POST /api/terminals/{handle}/macro-step`（合成 TN5250 対向で通常欄＋`secretRef` 秘密欄＋`Enter` 送信がホストへ届くこと、未認証・他ユーザー端末・他ユーザーマクロ・不存在マクロ・重複/交差 `start`・鍵なし拒否）。
  - `cargo test -j 2 -p ts5250-server --offline --locked` + T1 独立 `taskcheck`。
- **T2（Vue ビルド・Bun 単体試験・Linux 実 WebKitGTK 4.1 結合試験）**:
  - `PATH=/no-node-runtime bun ui/build.ts`（公式 `vue-tsc` 0 エラー + Vite ビルド）+ `ui/test/native-customization.test.ts`（`macrosStore` auth 切替クリア・`keybindingsStore` の `macro:<id>` 割当・`macro-engine` の `readOnly` / `mismatch` 停止検証）。
  - `scripts/customization-webview-smoke.py`: 無改造の `ts5250-server`（`--state-key` 付き・Node なし PATH）+ 無改造の `ui/dist/` + 合成 TN5250 ループバック対向に対し、実 Linux WebKitGTK 4.1 ウィンドウ上で:
    1. `DesignMenu.vue` でダークモード・スキン・タブシステム名を変更 → リロードおよびサーバー再起動後も保持されることを確認。
    2. `KeybindingsPanel.vue` でカスタムキー割当（および `macro:<id>` 割当）を追加・リロード後保持・キー入力による発火・削除を確認。
    3. TN5250 接続 → `MacroMenu.vue` で記録開始 → 通常欄＋非表示パスワード欄へ入力＋Enter → 記録停止・名前入力・秘密「保存する」選択で保存 → サーバー応答および `personal-state.json` に平文秘密がないことを確認 → ページリロード後もマクロ一覧に表示 → 改名 → 再生実行して合成ホストへ通常欄＋復号済みパスワード＋Enter が届くことを確認 → 削除を確認。
  - `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検。
- **T3（独立最終レビュー・台帳更新）**:
  - 独立最終 `review` → `docs/migration/snapshots/before-20261212-customization-linux.json` 保存 → `T13.customization-linux` を受入済みへ更新（既存 Vue との差分と未検証範囲を明記）→ `migration-progress.py --write` / `--check` / `test_migration_progress.py`。
