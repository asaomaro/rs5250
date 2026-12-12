# Requirements — `20261212-native-host-ui-linux`

## Goal
移行元の既存 Vue コンポーネント（`LauncherPane.vue`, `HostListPane.vue`, `SqlPane.vue`, `IfsPane.vue`, `SpoolPane.vue`, `CommandPane.vue`）を原則再利用し、Rust サーバーの現行 `/api/host/*` エンドポイントへ直接結線することで、Linux の実 WebView（WebKitGTK）からホスト一覧（ジョブ・オブジェクト・ユーザー）・SQL・IFS・スプール・コマンドの 5 操作を実行・失敗確認・取消・ログアウト時の機密および画面データ消去まで完了できる状態にする（移行受入経路 `T13.host-ui-linux`）。

## Scope
- `ui/src/native/host-api.ts`（現行 Rust `/api/host/*` 専用クライアント）と `ui/src/stores/hostCredentials.ts`（システム別・メモリ内限定の資格情報保持ストア、ログアウト／認証切替で自動消去、`localStorage` 非保存）を追加する。
- `ui/src/components/HostCredentialBar.vue`（再利用ペイン共通の最小資格情報入力バー：ユーザー名・マスク済みパスワード入力・共有システム限定の保存資格情報トグル・消去ボタン）を追加し、既存の `HostListPane.vue`, `SqlPane.vue`, `IfsPane.vue`, `SpoolPane.vue`, `CommandPane.vue` に組み込む。保存資格情報トグルは共有システム（`Scope::Shared`）のみ有効とし（個人システムでは無効化）、有効時はパスワード入力を無効化・非送信とする（Rust `/api/host/*` の排他契約と整合）。
- 既存 `LauncherPane.vue` の `openFeature` を更新し、結線済みの 7 入口（`list:jobs`, `list:objects`, `list:users`, `sql:query`, `ifs:files`, `spool:files`, `cmd:prompt`）を `workspaceStore` タブとして開けるようにする。未結線の機能（`plan:explain`, `transfer:data`, `msg:queue`, `pgm:call`, `pcml:call`, `dtaq:entries`, `svc:*`, `admin:*`）は引き続き `MSG_NATIVE_UNAVAILABLE` を表示し旧 API へフォールバックしない。
- `CommandPane.vue` は既存の画面・結果表示を再利用しつつ、現行 `/api/host/command` へ直接 CL コマンド文字列を送って実行・結果表示する最小入力・実行経路を備え、従来のテンプレート取得（`/api/host/command/template`）およびコマンド組立（`/api/host/command/build`）を抑止する。
- 各再利用ペイン内で現行 Rust `/api/host/*` に存在しない旧サブ操作および暗黙の自動通信は旧 URL へ一切送らず明示抑止する：
  - `HostListPane.vue`: ジョブ保留/解放/終了およびオブジェクト削除（`/api/host/action`）
  - `SqlPane.vue` + `sqlColumns.ts`: サーバー側カーソル継続（`/api/host/sql/:id/next`）、暖機（`/api/host/sql/warm`）、結果セット解放（`DELETE /api/host/sql/:id`）、補完用列自動取得（`/api/host/sql`）
  - `IfsPane.vue` + `ifsApi.ts`: 書込/削除/フォルダ作成/アップロード/リネーム/ダウンロード/ZIP（`/api/host/ifs/{write,delete,mkdir,upload,rename,download,zip}`）および上限自動取得（`GET /api/host/ifs/limits`）
  - `SpoolPane.vue`: PDF / HTML ダウンロード（`/api/host/spool/pdf`, `/api/host/spool/html`）
  - `CommandPane.vue`: テンプレート取得（`/api/host/command/template`）、コマンド組立（`/api/host/command/build`）
- `ui/provenance.json`・`ui/README.md` を更新し、`PATH=/no-node-runtime` で `bun ui/build.ts`（公式 `vue-tsc` + Vite）を通す。
- ユニット試験（`ui/test/native-host-api.test.ts`）と、Linux 実 WebView（WebKitGTK on Xvfb）でビルド済み `ui/dist/` を実 `ts5250-server`＋合成 Hostserver に対して操作検証する `scripts/host-ui-webview-smoke.py` を追加する。

## Out of Scope
- 既存 Vue を破棄した別 UI の新規作成、通常配信先 `web/` の全面切替（`AGENTS.md` の規約により承認範囲外の置換は行わず、本 work では `ts5250-server --web-root ui/dist` の製品入口で検証・受入記録し、`web/` 非切替の前提を証跡および台帳注記へ明記する）。
- 旧 Node.js 版 REST/WS API（`/api/host/list/*`, `/api/host/sql`, `/api/host/spools`, `/api/host/command/template`, `/api/host/ifs/limits` 等）の互換層や自動移行処理。
- 未結線ペイン（実行計画・データ転送・メッセージ・プログラム/PCML・DTAQ・監視・管理画面）の実装。
- Windows x86_64 環境および実 IBM i 実機での検証（`T13.host-ui-windows` は別経路、実機未確認は証跡へ明記する）。

## Acceptance Criteria
- [ ] AC1: (既存 Vue 再利用とランチャー結線・旧 URL 通信ゼロ)
  既存の `LauncherPane.vue`・`PanePool.vue`・`HostListPane.vue`・`SqlPane.vue`・`IfsPane.vue`・`SpoolPane.vue`・`CommandPane.vue` の画面構造・スタイルを再利用し、システム選択後に 7 入口（`list:jobs`, `list:objects`, `list:users`, `sql:query`, `ifs:files`, `spool:files`, `cmd:prompt`）がワークスペースタブとして開く。未結線機能は `MSG_NATIVE_UNAVAILABLE` を出し、ペイン内の未結線サブ操作および暗黙の自動通信（`sql/warm`, `sqlColumns`, `DELETE /api/host/sql/:id`, `ifs/limits`, `spool/pdf|html`, `host/action`, `command/template|build`）を含めて旧 API URL へ一切通信しない。
- [ ] AC2: (ネイティブ `/api/host/*` 結線と 5 機能の完了)
  `ui/src/native/host-api.ts` を通じて、以下 5 機能が現行 Rust `/api/host/*` と結線され、実 `ts5250-server`＋合成 Hostserver に対して成功応答を画面へ描画できる。
  1. ホスト一覧（`HostListPane.vue`）: `/api/host/lists/jobs`, `/api/host/lists/objects`, `/api/host/lists/users`
  2. SQL（`SqlPane.vue`）: `/api/host/sql/query`（結果表描画・CSV 出力維持）
  3. IFS（`IfsPane.vue` + `ifsApi.ts`）: `/api/host/ifs/list`, `/api/host/ifs/read`（一覧・プレビュー描画）
  4. スプール（`SpoolPane.vue`）: `/api/host/lists/spools`, `/api/host/spool/read`（一覧・SCS 帳票本文描画）
  5. コマンド（`CommandPane.vue`）: `/api/host/command`（直接 CL コマンド入力・実行・終了コードおよびメッセージ表示）
- [ ] AC3: (資格情報のメモリ内限定保持・非永続・ログアウト時の機密および画面データ消去)
  ホスト資格情報は `ui/src/stores/hostCredentials.ts` でメモリ内のみに保持し、`localStorage` / `sessionStorage` へ一切保存しない。パスワード入力欄は `type="password"` でマスクし、共有システム限定の保存資格情報トグル有効時はパスワード入力を無効化・非送信とする。エラー表示・コンソール出力へパスワード本文を露出しない。認証切替（`authStore.identity` 変化）またはログアウト時に、全システム分のメモリ内資格情報を即時消去し、進行中の `/api/host/*` リクエストを `AbortController` で中断して遅延応答を破棄し、5 ペインの表示済みホスト結果（タブ・一覧・SQL 結果・IFS・スプール・コマンド結果）を次利用者へ持ち越さない。
- [ ] AC4: (失敗・権限・TLS fail-closed・取消の明示処理)
  資格情報未入力・`401`/`403` 権限エラー・`409 CONFLICT`（TLS CA 未設定時の fail-closed：平文へフォールバックせず拒否）・`422 HOST_REJECTED`・`504 HOST_TIMEOUT` に対し、各ペインが安全な日本語エラーを表示してクラッシュせず操作継続できる。進行中リクエストの明示キャンセル・再実行・ペインアンマウント（タブ閉鎖）・ログアウト／認証切替時に `AbortController` で中断し、古い応答が新しい表示を上書きしない（`PanePool.vue` の `:active` 切替時は既存設計どおり状態を維持する）。
- [ ] AC5: (Node なしビルド・型検査・Linux 実 WebView 結合検証・既存 Vue 比較記録)
  `PATH=/no-node-runtime` で `bun ui/build.ts`（公式 `vue-tsc` + Vite）と `bun test ui/test/native-host-api.test.ts` が成功し、Linux 実 WebView（WebKitGTK on Xvfb）でビルド済み `ui/dist/` を実 `ts5250-server` 経由で操作する `scripts/host-ui-webview-smoke.py` が AC1〜AC4 を検証し、`aidev smoke` に退行がない。既存 Vue との機能・操作・状態遷移・外観の比較結果（欠落・変更・未検証）を `task-results.md` / `test-result.md` に明記する。
