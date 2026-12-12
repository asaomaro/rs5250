# Requirements — `20261212-native-customization-linux`

## 目的
移行進捗台帳（`docs/migration/progress.json`）の `T13.customization-linux`（`linux x86_64`, 重み `1/28`: 「外観・キー割当・マクロを画面から保存・再利用する」）を受入基準まで実装・検証する。
`AGENTS.md` の既存 Vue 再利用規約に従い、既存の `ui/src/components/{DesignMenu,KeybindingsPanel,MacroMenu}.vue` および `ui/src/stores/{appearance,keybindings,macros}.ts`（`viewSettings.ts` は `KeybindingsPanel.vue` の表示ラベル参照として読み取り専用再利用）・`ui/src/macro-{record,engine}.ts` を原則再利用し、Rust サーバー（`crates/server`）のネイティブ API と結線する。

## 対象範囲
1. **外観（Appearance）の保存・再利用**
   - 既存 Vue の `DesignMenu.vue`（スキン・表示モード `light`/`dark`/`system`・タブにシステム名表示）と `useTheme.ts` / `useSkin.ts` / `stores/appearance.ts` を再利用する。
   - Rust サーバーに `GET /api/settings/appearance` および `PUT /api/settings/appearance` を追加し、既存の `SettingsStore::appearance` / `set_appearance`（`Theme::{System, Light, Dark}` + `font_points: 8..=48`、認証・所有者境界付き）へ永続化する。
   - 画面から表示モード・スキン・タブ表示を切り替えると即時反映され、リロード・サーバー再起動後も再利用できる。
2. **キー割当（Keybindings）の保存・再利用**
   - 既存 Vue の `KeybindingsPanel.vue` と `stores/keybindings.ts` を再利用する。
   - 画面からキーコンボを追加・削除・初期設定へ戻す操作ができ、リロード後も保存済み割当が再利用される。マクロ再生 (`macro:<id>`) への割当も画面から選択・実行できる。
3. **マクロ（Macros）の記録・保存・改名・削除・再生**
   - 既存 Vue の `MacroMenu.vue`・`stores/macros.ts`・`macro-record.ts`・`macro-engine.ts` を再利用し、`session-controller.ts` のネイティブ TN5250 経路（`sendKey` 時の `recordSend` 呼び出し、および `sendKeyWithFields` のネイティブ送信）を結線する。
   - Rust サーバーに `GET /api/macros`・`POST /api/macros`・`PUT /api/macros/{id}`・`DELETE /api/macros/{id}`（既存 `SettingsStore::{list_macros,save_macro,resolve_macro,remove_macro}` を利用した AEAD 暗号化保存・所有者分離）と、`POST /api/terminals/{handle}/macro-step`（再生時にサーバー側で `secretRef` を所有者検証・復号して端末へ適用し、平文秘密をブラウザーへ返さない）を追加する。
   - 認証境界変更（ログアウト・別アカウント切替）時に `macrosStore` を即時クリアする。
   - 鍵未設定（`SettingsStore` に `SecretKey` なし）環境では `canStoreSecrets: false` とし、マクロ保存は fail-closed で拒否する（秘密を平文保存しない）。

## 対象外（未検証として明記）
- Windows 環境での検証（`T13.customization-windows`）
- 実 IBM i ホスト接続・OS IME 入力
- 既存 `web/` 配信先の切替・旧 Node 互換層や初回自動移行の追加

## 受け入れ基準（AC）
- [ ] AC1: （外観 API と UI 再利用）`GET /api/settings/appearance`・`PUT /api/settings/appearance` が `Authority` / `Scope`（`LocalPersonal` / `Owned(user)`）を強制し、`Theme` と `font_points` (`8..=48`) の範囲外を拒否・永続化する。既存 `DesignMenu.vue` の表示モード (`theme`) はサーバー永続化されリロードおよびサーバー再起動後も保持される（`skin`・`showTabSystemName` は同一オリジン `localStorage` に保持、`font_points` は API 契約と既存値の保全を維持）。
- [ ] AC2: （キー割当 UI の保存・再利用）既存 `KeybindingsPanel.vue` からカスタムキー割当の追加・削除・初期化と `macro:<id>` 割当ができ、リロード後も再利用され、端末入力で発火する。
- [ ] AC3: （マクロ CRUD・暗号化保存・認可・秘密非露出）`/api/macros` の一覧・作成・改名・削除が認証と所有者境界を強制し（他ユーザーの取得・改名・削除・再生参照は拒否）、平文の秘密値が `GET/POST/PUT /api/macros` レスポンスやディスク上の `personal-state.json` に一切露出せず、鍵未設定時は fail-closed となる（全マクロを AEAD 暗号化保存するため鍵未設定時は `prompt`/`skip` マクロも保存不可とする既存 Vue との差分を受入比較へ明記する）。
- [ ] AC4: （ネイティブ TN5250 マクロ記録・再生と秘密差し込み）ネイティブ TN5250 セッションで通常欄・非表示欄（パスワード欄）の入力と AID 送信を記録・保存し、再生時に `POST /api/terminals/{handle}/macro-step` 経由でサーバー内部復号・送信され、ホストへ正しい欄データと AID が届く。異常系（未認証・不一致画面・未存在マクロ・他ユーザーマクロ・他ユーザー端末ハンドル・鍵なし・閲覧専用セッション）は安全に停止・拒否される。
- [ ] AC5: （Linux 実 WebView 結合検証・Node 非依存・台帳更新）Node なしビルド（`PATH=/no-node-runtime bun ui/build.ts`）と Rust テスト（`cargo test -p ts5250-server --offline --locked`）、さらに無改造の `ts5250-server` + `ui/dist/` を用いた Linux 実 WebKitGTK 4.1 結合試験（外観変更＋リロード保持、キー割当追加＋リロード保持、マクロ記録・保存・リロード後一覧保持・改名・再生・削除・秘密非露出）および `DISPLAY=:98 aidev smoke` を通過し、独立最終レビュー後に `T13.customization-linux` を受入済みへ更新する。
