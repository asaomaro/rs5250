# タスク検証

## T1: Rust サーバーの関連付け失敗・期限切れフォールバックと統合試験
- `crates/server/src/terminal/registry/{mod.rs,runner.rs}`・`crates/server/src/application/terminals.rs` に `AssociationIssue::{Failed, Timeout}` と `run_associated` の ACS 準拠フォールバックを実装（`printer::Error::Access(_)` 時は表示を起動せず `Phase::Closed`、非認可の失敗・期限切れ時は失敗/期限切れプリンターを回収して `IBMASSOCPRT` なしで 5250 表示端末を起動し `/api/terminals/{handle}/printer` へ `{"state":"unavailable","reason":"failed"|"timeout"}` を返却）
- `crates/server/tests/server.rs` で無名応答・プリンター TLS 失敗・接続拒否・容量到達 `attach` 失敗・10 秒期限切れ・待ち中 `DELETE`・表示側独自失敗の区別・手動プリンター所有権保護を全検証
- `cargo fmt -p ts5250-server -- --check`: exit 0
- `cargo test -p ts5250-server -j 2 --offline --locked`: 104 passed（50 unit + 2 account_init + 52 integration、0 failed、0 warnings）
- T1 独立 taskcheck: round 1（must 1: `printer::Error::Access(_)` 認可境界修正）→ round 2 `CHECK ok / FINDINGS 0`
