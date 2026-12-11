# 仕様策定: 20261211-native-association-failure

## 設計方針
- ACS 原典（`acshod2.jar` `AssociatedPrinterSession5250::{startTheTimer, run, createAndRunTerminal}`、`research.md` 1 節）および移行元（`ws-handler.ts::prepareAssociation`、`research.md` 2 節）に合わせ、関連プリンターの装置名待機が失敗または期限切れになっても、失敗/期限切れプリンターを確実に回収したうえで `IBMASSOCPRT` なしで 5250 表示端末を起動し、構造化された失敗理由をクライアントへ通知する。
- 表示端末自身の接続・TLS・認可失敗および `stopping`/`unclaimed` による中断、ならびに `IBMASSOCPRT` 宣言済み後の初回画面前中断（`crates/server/tests/server.rs:3078-3117`）の既存契約は維持する。
- 全検証と独立点検の完了後、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` / `progress.md` の `T10.association-failure-linux` を受入済みへ更新する。

## 変更設計

### 1. Rust サーバーの関連付け失敗・期限切れフォールバック（`crates/server`）
- `crates/server/src/terminal/registry/mod.rs:76-89, 482-512`:
  - `pub(crate) enum AssociationIssue { Failed, Timeout }` を追加し、`as_str()` で `"failed"` / `"timeout"` を返す。
  - `PrinterAssociation` に `Unavailable(AssociationIssue)` を追加する。
  - `AssociationView::Unavailable` を `AssociationView::Unavailable(Option<AssociationIssue>)` とし、`publish_association()` で `PrinterAssociation::Unavailable(issue)` を `AssociationView::Unavailable(Some(*issue))` に写像する（既存の他 `Unavailable` 分岐は `Unavailable(None)` を維持）。
- `crates/server/src/terminal/registry/runner.rs:82-123`:
  - `run_associated` の失敗・期限切れ分岐を以下へ変更する:
    1. `self.printers.attach(...)` が失敗した場合: `self.entry.state` の `association` を `PrinterAssociation::Unavailable(AssociationIssue::Failed)` へ更新し、`options.associated_printer = None` のまま `self.run_5250(transport, options, startup, None).await` を実行して返す。
    2. `self.printers.attach(...)` が成功した場合: `deadline = Instant::now() + ASSOCIATED_DEVICE_WAIT`（10 秒、`runner.rs:28`）まで `tokio::time::timeout_at(deadline, printer.device())` を待機する（`stopping`・`unclaimed` と `tokio::select!`）。
       - `stopping` または `unclaimed`: 既存どおり `drop(startup); printer.close().await;` を実行し、`Phase::Closed` を返す（表示端末を起動しない）。
       - `Ok(Ok(name))`: 既存どおり `options.associated_printer = Some(name.as_str().encode_utf16().collect())` を設定して `self.run_5250(transport, options, startup, Some(&printer)).await` を実行し、終了後に `printer.close().await` する。
       - `Ok(Err(_))`（無名応答・接続拒否・TLS 拒否・起動前終了）: まず `printer.close().await` でプリンターを回収し、`self.entry.state` の `association` を `PrinterAssociation::Unavailable(AssociationIssue::Failed)` へ更新したうえで、`options.associated_printer = None` のまま `self.run_5250(transport, options, startup, None).await` を実行する。
       - `Err(_elapsed)`（`ASSOCIATED_DEVICE_WAIT` 期限切れ）: まず `printer.close().await` で応答のないプリンターを回収し、`self.entry.state` の `association` を `PrinterAssociation::Unavailable(AssociationIssue::Timeout)` へ更新したうえで、`options.associated_printer = None` のまま `self.run_5250(transport, options, startup, None).await` を実行する。
- `crates/server/src/application/terminals.rs:122-160`:
  - `GET /api/terminals/{handle}/printer` で `AssociationView::Unavailable(Some(issue))` のとき `{"state":"unavailable","reason":issue.as_str()}` を返す。`AssociationView::Unavailable(None)` は既存どおり `{"state":"unavailable"}` を返す。秘密・装置名・ホスト名は一切出力しない。

### 2. 通常配信画面の通知表示（`web/assets/terminal.js`）
- `web/assets/terminal.js:49-50`:
  - `messages.associatedPrinterFailed = '関連プリンターを準備できなかったため表示端末のみで接続しました'`
  - `messages.associatedPrinterTimeout = '関連プリンターの待機が期限切れになったため表示端末のみで接続しました'`
- `web/assets/terminal.js:236-262`:
  - `refreshPrinterLink()` で `link.ok && link.value.state === 'unavailable'` を受け取った際、`printerLinkAbsent = true` とし、`losePrinterLink()` 後に `link.value.reason === 'failed'` なら `report(messages.associatedPrinterFailed)`、`link.value.reason === 'timeout'` なら `report(messages.associatedPrinterTimeout)` を表示する。関連帳票ボタン（`#terminal-associated-printer`）は非表示のまま維持し、表示端末のフォーカスと入力を妨げない。

### 3. 統合試験と Linux 実 WebView 結合検証
- `crates/server/tests/server.rs`:
  - `associated_display_requires_a_name_and_keeps_manual_printer_ownership`（`server.rs:3015-3075`）を更新し、無名プリンター応答時に (a) プリンターソケットが回収されること、(b) 表示側 Telnet NEW-ENVIRON に `IBMASSOCPRT` が含まれないこと、(c) 表示端末が `open` になり画面・入力が成立すること、(d) `/printer` が `{"state":"unavailable","reason":"failed"}` を返すことを検証し、後半の手動プリンター所有権保護テストもそのまま維持する。
  - 新規テスト `associated_display_falls_back_on_timeout_and_distinguishes_display_failure_and_cancel` を追加し、以下を検証する:
    1. プリンター接続拒否（即時 close 済みポート）および `attach` 失敗（プリンター上限到達時）でも、`IBMASSOCPRT` なしで表示端末が `open` となり `/printer` が `{"state":"unavailable","reason":"failed"}` を返すこと。
    2. 応答しないプリンターで `ASSOCIATED_DEVICE_WAIT`（10 秒）期限切れ後、プリンターソケットが EOF で回収され、`IBMASSOCPRT` なしで表示端末が `open` となり `/printer` が `{"state":"unavailable","reason":"timeout"}` を返すこと。
    3. プリンター失敗かつ表示側ホストも接続不可のときは表示端末自体が `failed` となり、関連付け失敗と表示自身の失敗が区別されること。
    4. 装置名待ち中にクライアントが `DELETE /api/terminals/{handle}`（`stopping`）を送った場合、表示側リスナーへ接続せずプリンターが回収され `closed` となること（`unclaimed` 回収は既存 `unclaimed_associated_display_releases_both_native_connections` と併せて確認）。
- `crates/desktop/src/main.rs:184-215, 480-488`:
  - `--smoke-test` 専用 `observeAssociation()` の `association-ui` イベントに `notice`（`'failed'` / `'timeout'` / `''`、`#terminal-status` の固定メッセージ判定）を追加する。
- `scripts/terminal-webview-smoke.py`:
  - `--associated-failure` オプションを追加（`--account-server` 必須、他モードと排他）し、Linux 実 WebView（WebKitGTK + 専用 Xvfb、Node 無し PATH）で 2 回連続実行する。各回で (1) 無名プリンター失敗 → `notice == 'failed'`・`available == False`・表示端末 `terminal == True`・`IBMASSOCPRT` 不在・キーボード入力/AID/切断、(2) 応答しないプリンター期限切れ（10 秒）→ `notice == 'timeout'`・`available == False`・表示端末 `terminal == True`・`IBMASSOCPRT` 不在・キーボード入力/AID/切断、を検証する。

### 4. 無退行検証と進捗台帳更新
- `cargo test -p ts5250-server --offline --locked`、`scripts/terminal-webview-smoke.py --associated-printer`（成功経路回帰）、`DISPLAY=:98 aidev smoke`（`.aidev/config.yml` の `smokeCommand` 19 本）の通過を確認する。
- `docs/migration/policy.md:31-46` に従い、全実装・結合検証・独立点検をコミット確定したうえで前回スナップショット `docs/migration/snapshots/before-20261212-association-failure-linux.json` を保存し、`docs/migration/progress.json` の `T10.association-failure-linux`（重み `1/12`）のみを受入済みへ更新して、`python3 scripts/migration-progress.py --write`（`docs/migration/progress.md` 生成）・`python3 scripts/migration-progress.py --check`・`python3 -I scripts/tests/test_migration_progress.py` を通過させる。`T10.association-failure-windows` や他未検証経路は変更しない。

## AC と設計の対応
- AC1: 変更設計 1・3（無名・接続拒否・attach 失敗時のプリンター回収、`IBMASSOCPRT` 不在、`open`、`/printer` `reason: "failed"` の `crates/server` 統合試験）
- AC2: 変更設計 1・3（`ASSOCIATED_DEVICE_WAIT` 期限切れ時のプリンター回収、`IBMASSOCPRT` 不在、`open`、`/printer` `reason: "timeout"`、表示自身失敗との区別、`stopping`/`unclaimed` 中断の `crates/server` 統合試験）
- AC3: 変更設計 2・3（`web/assets/terminal.js` の通知表示、`crates/desktop` `association-ui` `notice`、`scripts/terminal-webview-smoke.py --associated-failure` の Linux 実 WebView 2 回連続検証）
- AC4: 変更設計 4（`cargo test -p ts5250-server`、`--associated-printer` 成功経路回帰、`DISPLAY=:98 aidev smoke` 19 本の無退行確認）
- AC5: 変更設計 4（前回スナップショット保存・`T10.association-failure-linux` のみ更新・`migration-progress.py --write/--check`・`test_migration_progress.py`）
