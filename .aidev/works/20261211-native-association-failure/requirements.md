# 要件定義: 20261211-native-association-failure

## 背景・目的
- 移行進捗台帳 `docs/migration/progress.json` の `T10.association-failure-linux`（`関連プリンター失敗時にもACSに沿う表示動作を得る`、linux x86_64、重み 1/12）は、成功時の関連プリンター起動は受入済みだが、装置名待ちの失敗・期限切れ時に現行 Rust 実装が表示端末の起動自体を失敗させる点が ACS 原典および移行元 TypeScript と相違するため `remaining` となっている。
- ACS 同梱 `acshod2.jar` の `com.ibm.eNetwork.HOD.AssociatedPrinterSession5250`（`startTheTimer` / `run` / `createAndRunTerminal`）では、関連プリンターの装置名待機タイマーが満了した場合でも表示端末を起動する経路があり、移行元 `packages/server/src/ws-handler.ts::prepareAssociation` でも関連プリンター失敗・期限切れ時は `IBMASSOCPRT` を付けずに表示端末を開き、理由を利用者へ通知する。
- 本 work では、関連プリンターの装置名待ち失敗（接続失敗・無名応答・アタッチ不可）および期限切れ（`ASSOCIATED_DEVICE_WAIT` 満了）時に、失敗/期限切れしたプリンターを回収しつつ `IBMASSOCPRT` なしで 5250 表示端末を起動し、構造化された理由を `/api/terminals/{handle}/printer` 経由で通知する動作を Rust サーバーと通常配信画面 `web/` へ実装・検証し、Linux 実 WebView 結合と独立点検のうえで `T10.association-failure-linux` を受入済みへ更新する。

## スコープ
### 対象
1. **Rust サーバー（`crates/server`）**:
   - `terminal::registry` に `AssociationIssue`（`Failed` / `Timeout`）と `PrinterAssociation::Unavailable(Option<AssociationIssue>)` を導入する。
   - `Runner::run_associated` で関連プリンターの `attach` 失敗、装置名取得失敗（無名応答・接続失敗・TLS 拒否・起動前切断）、または `ASSOCIATED_DEVICE_WAIT` 期限切れが発生した場合、アタッチ済みプリンターがあれば `printer.close().await` で確実に回収したうえで `AssociationIssue::{Failed, Timeout}` を記録し、`options.associated_printer = None` のまま `run_5250(..., None)` で 5250 表示端末を起動する。
   - 装置名待ち中に表示側が `stopping` または `unclaimed` になった場合は表示を起動せずプリンターを回収して `Phase::Closed` とする。
   - 表示端末自身の接続・TLS・認可失敗は通常どおり表示失敗とし、関連付け失敗と区別する。
   - `IBMASSOCPRT` を既にホストへ宣言した後の接続中プリンター喪失（初回画面到達前の中断）や、成功時の関連付け・手動プリンター保護の既存契約は維持する。
   - `GET /api/terminals/{handle}/printer` で `Unavailable(Some(Failed))` 時は `{"state":"unavailable","reason":"failed"}`、`Unavailable(Some(Timeout))` 時は `{"state":"unavailable","reason":"timeout"}`、`Unavailable(None)` 時は既存どおり `{"state":"unavailable"}` を返す（秘密・装置名・ホスト名は含めない）。
2. **通常配信画面（`web/assets/terminal.js`）**:
   - `refreshPrinterLink()` が `state === 'unavailable'` かつ `reason === 'failed' | 'timeout'` を受け取ったとき、関連帳票ボタンを非表示に保ったまま表示端末の入力を継続し、`#terminal-status` へ日本語の理由通知を表示する。
3. **検証（Rust 統合試験・Linux 実 WebView）**:
   - `crates/server/tests/server.rs` の関連プリンター試験を更新・拡充し、無名/失敗時と期限切れ時の両方で (a) 失敗プリンターソケットの回収、(b) 表示側 Telnet NEW-ENVIRON に `IBMASSOCPRT` が送出されないこと、(c) 表示端末が `open` になり画面・入力が成立すること、(d) `/printer` が `{"state":"unavailable","reason":"failed"|"timeout"}` を返すこと、(e) 表示側の独自接続失敗時は表示自体が `failed` になること、(f) 装置名待ち中に表示側が `DELETE`（`stopping`）または `unclaimed` になった場合は表示を起動せずプリンターを回収して `closed` になることを検証する。
   - Linux 実 WebView（`scripts/terminal-webview-smoke.py` へ `--associated-failure` 経路追加、または既存 `--associated-printer` と並列の専用検証）で、関連プリンター失敗および期限切れ時に表示端末が開き通知が表示され、入力・AID・切断まで完了することを 2 回連続検証する。
4. **進捗台帳更新（`docs/migration/progress.json` / `progress.md`）**:
   - 実装・結合検証・独立点検をコミット確定後、`docs/migration/policy.md` に従い前回スナップショットを保存して `T10.association-failure-linux`（重み 1/12）のみを受入済みへ更新する。

### 対象外
- Windows（`T10.association-failure-windows` は未検証のまま保持する）
- 実機 IBM i での関連プリンター失敗測定
- 再利用 Vue（`ui/`）への関連プリンター UI 結線（未結線機能として据え置き）
- `AGENTS.md`・`.aidev/requests/20261205-web-reuse-audit.md` の変更

## 受け入れ基準（AC）
- [ ] AC1: 関連プリンターの装置名待ち失敗（無名応答・接続拒否・attach 失敗）時に、失敗プリンターが回収され、`IBMASSOCPRT` を送出せずに 5250 表示端末が `open` となり、`GET /api/terminals/{handle}/printer` が `{"state":"unavailable","reason":"failed"}` を返すことを `crates/server` 統合試験で実証する。
- [ ] AC2: 関連プリンターの装置名待ち期限切れ（`ASSOCIATED_DEVICE_WAIT` 満了）時に、応答しないプリンターソケットが回収され、`IBMASSOCPRT` を送出せずに 5250 表示端末が `open` となり、`GET /api/terminals/{handle}/printer` が `{"state":"unavailable","reason":"timeout"}` を返すこと、表示自身の接続失敗とは区別されること、および装置名待ち中の `stopping`/`unclaimed` では表示を起動せずプリンターを回収して `closed` となることを `crates/server` 統合試験で実証する。
- [ ] AC3: Linux 実 WebView（WebKitGTK + 専用 Xvfb、Node 無し PATH）で、関連プリンター失敗・期限切れ時に「関連帳票」ボタン非表示のまま表示端末が開き、`#terminal-status` へ通知が表示され、キーボード入力・AID 送信・切断が成立することを 2 回連続実証する。
- [ ] AC4: 既存の関連プリンター成功経路・手動プリンター保護・`cargo test -p ts5250-server`・`DISPLAY=:98 aidev smoke`（19 本）に退行がない。
- [ ] AC5: `docs/migration/policy.md` に従い前回スナップショットを保存したうえで `T10.association-failure-linux` のみ受入済みへ更新し、`migration-progress.py --check` と `test_migration_progress.py` が通り、未検証範囲（Windows・実機等）を明記する。
