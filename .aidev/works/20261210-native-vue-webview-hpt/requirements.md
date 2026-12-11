# 要件定義: 20261210-native-vue-webview-hpt

## 背景・目的
- 移行進捗台帳 `docs/migration/progress.json` の `T13.printer-hpt-linux`（`HPT帳票を選びファイル取得する`、linux x86_64、重み 1/56）は、サーバー側の HPT ライブラリ受信・HTTP `/file` 配信は検証済みだが、Linux 実 WebView（WebKitGTK）での結合検証が未実施のため `remaining` のまま残っている。
- また、再利用 Vue（`ui/`）側でも `PrinterPane.vue` は `host_transformed`（HPT）の非プレビュー表示・`/file` ダウンロード・明示 EOJ 判断を持つが、実 `ts5250-server` HTTP 対向での HPT 検証は未実施である。
- 本 work では、Linux 実 WebView（`ts5250-desktop` + `ts5250-server` + 合成 HPT プリンター対向）で製品配信画面 `web/` の HPT 取得・明示 EOJ・失効時消去を検証して `T13.printer-hpt-linux` の受入条件を満たし、併せて再利用 Vue（`ui/`）の実 HTTP HPT 検証を追加する。

## スコープ
### 対象
1. `scripts/terminal-webview-smoke.py` へ `--printer-hpt` 検証経路を追加し、Linux 実 WebView（WebKitGTK + Xvfb）で以下を検証する:
   - `transform_to: "*HP4"` の保存プリンター設定から接続し、不透明バイト列（例: PCL 風エスケープを含むバイナリ）を HPT 帳票として受信する。
   - プレビュー iframe が生成されず印刷ボタンが無効であること（HPT 非プレビュー契約）。
   - 実 WebView のダウンロード操作（`#printer-download`）で `ts5250-report-1.prn` が取得され、受信バイト列がホスト送出値と完全一致すること。
   - ダウンロードだけではホストへ EOJ 応答を送らないこと。
   - 明示 EOJ 判断（1 件目 `written`、2 件目 `cancel`）がホストへ正しい応答コードで送信されること。
   - 切断・ログアウト（セッション失効）後に画面のダウンロードリンク・帳票一覧が消去され、サーバー側でも `/file` が再取得できないこと。
2. `scripts/native-vue-client-smoke.py` / `ui/test/native-session-live.ts` へ再利用 Vue の HPT 実 HTTP 検証（`format: 'host_transformed'`, `/preview` 404, `/file` バイナリ一致, 明示 EOJ, ログアウト消去）を追加する。
3. 必要な修正（製品 `web/`・`crates/desktop`・`ui/` に HPT 実 WebView 結合上の欠陥が見つかった場合のみ）を行う。
4. 全検証と独立レビュー完了後に `docs/migration/policy.md` に従い `docs/migration/progress.json` の `T13.printer-hpt-linux` を受入済みへ更新し、`scripts/migration-progress.py --write` / `--check` および `test_migration_progress.py` を通過させる。

### 対象外
- Windows（WebView2）での HPT 検証（`T13.printer-hpt-windows` は未検証のまま保持する）
- 実機 IBM i での HPT 接続、OS 実印刷・自動 PDF 出力
- 通常配信先 `web/` の `ui/dist` への切替
- `AGENTS.md`・`.aidev/requests/20261205-web-reuse-audit.md` の変更

## 受け入れ基準（AC）
- [ ] AC1: `scripts/terminal-webview-smoke.py --printer --printer-hpt` が Linux 実 WebView（WebKitGTK + 専用 Xvfb、Node 無し PATH）で 2 回連続成功し、HPT 帳票の非プレビュー・実ファイル取得（`ts5250-report-1.prn` の不透明バイト列一致）・ダウンロード時 EOJ 判断応答未送信を実証する。
- [ ] AC2: 同 smoke で 1 件目の明示 EOJ 判断（`written`）と 2 件目の明示 EOJ 判断（`cancel`）が合成ホストへ期待どおり送信され、切断・ログアウト後に DOM 状態とサーバー保護帳票（`/file`）が消去・拒否されることを実証する。
- [ ] AC3: `scripts/native-vue-client-smoke.py`（再利用 Vue ストア＋実 `ts5250-server` HTTP）で HPT 帳票の `format === 'host_transformed'`・`/preview` 不在・`/file` 不透明バイト一致・明示 EOJ 判断・ログアウト消去を実証する。
- [ ] AC4: 既存 smoke（`aidev smoke` 19 本・SCS `--printer`・Vue 44 本テスト）に退行がない。
- [ ] AC5: `docs/migration/policy.md` に従い前回スナップショットを保存したうえで `T13.printer-hpt-linux` のみ受入済みへ更新し、`migration-progress.py --check` と `test_migration_progress.py` が通り、未検証範囲（Windows・実機・自動印刷等）を明記する。
