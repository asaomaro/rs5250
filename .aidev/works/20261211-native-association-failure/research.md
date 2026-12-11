# 事前調査: 20261211-native-association-failure

## 1. ACS 原典の確認（`acs/IBMiAccess_v1r1.zip` → `acsbundle.jar` → `plugins/emulator/acshod2.jar`）
- `com.ibm.eNetwork.HOD.AssociatedPrinterSession5250` を `/tmp/rs5250-acs-research/` に展開し、フィールドとメソッドのバイトコードを直接検査した。
- 確認した事実（コード・コメントは複写せず手順と定数のみ記録）:
  - コンストラクタは `5250AssocPrinterSessionConnectionTimeout` を `connectionTimeout` へ読み込み、`startTheTimer()` を呼ぶ。
  - `startTheTimer()` は `connectionTimeout > 0` のときスレッド `"5250 Assoc Printer Timer"` を起動する。
  - `run()` は `!startTerminal` の間 `Object.wait(connectionTimeout)` で待機し、満了時に依然 `!startTerminal` であれば `createAndRunTerminal()` を呼び出し、**関連プリンターのワークステーション ID を得られないまま表示端末を起動する**。

## 2. 移行元 TypeScript の確認（`../ts5250/packages/server/src/ws-handler.ts:653-697, 941-1000`）
- `prepareAssociation` / `startAssociatedPrinter` は、関連プリンター設定の不正（`invalid`）、開始失敗（`failed`）、装置名待機タイムアウト（`timeout`）のいずれでも例外で表示接続を止めず、`opts.associatedPrinter` を設定せずに表示端末を開き、`opened` 応答へ `associatedPrinterIssue` を載せて利用者へ通知する。
- ただし、装置名待ちの間にクライアント接続が切れた場合（`this.disposed`）は表示を作らず、起こしたプリンターを回収する。

## 3. 現行 Rust 実装の確認
- `crates/server/src/terminal/registry/runner.rs:28, 82-123`:
  - `ASSOCIATED_DEVICE_WAIT = Duration::from_secs(10)`。
  - `run_associated` は現在 `self.printers.attach(...)` の失敗、および `before_deadline(printer.device(), deadline)` の失敗・期限切れのいずれでも `associated_failure()`（`Phase::Failed(Some(FailedConnection::AssociatedPrinter))`）を返して表示端末の接続を行わない。
  - 既存の `stopping` / `unclaimed` 分岐は `drop(startup); Phase::Closed` と `printer.close().await` で正しく回収している。
  - `IBMASSOCPRT` を既に送出した後・初回画面到達前にプリンターが失われた場合（`runner.rs:139, 155`、`server.rs:3078-3117`）は `associated_failure()` で中断する既存契約がある。
- `crates/server/src/terminal/registry/mod.rs:76-89, 482-512`:
  - `PrinterAssociation` は `None / Device / Starting / Linked(Weak<printer::Entry>)`、`AssociationView` は `None / Device / Connecting / Unavailable / Linked(Arc<printer::Entry>)`。
- `crates/server/src/application/terminals.rs:122-160`:
  - `GET /api/terminals/{handle}/printer` が `AssociationView` を JSON `{"state": ...}` として返す。
- `web/assets/terminal.js:236-262, 340-344`:
  - 表示端末が最初に開いたとき（`entering`）に `report(messages.connected)` を 1 回だけ出し、`refreshPrinterLink()` を呼ぶ。
  - `refreshPrinterLink()` が `GET /api/terminals/{handle}/printer` の `state === 'unavailable'` を受け取った際に `reason`（`failed` / `timeout`）に応じて `#terminal-status` へ通知を出せば、以降の通常ポーリングで上書きされず表示端末の入力も継続できる。
- `crates/desktop/src/main.rs:184-215, 480-488`:
  - `--smoke-test` 専用 `observeAssociation()` が `association-ui` イベントを出力しており、`#terminal-status` の関連付け失敗通知種別を追加すれば Linux 実 WebView 結合試験で通知表示まで検証できる。

## 4. 移行進捗台帳（`docs/migration/progress.json`, `docs/migration/policy.md`）
- `T10.association-failure-linux`（重み `1/12`、linux x86_64）の受入条件: 「装置名待ちの失敗・期限切れをACSのタイマー経路と実通信で照合し、通知と表示起動を確認する。」
