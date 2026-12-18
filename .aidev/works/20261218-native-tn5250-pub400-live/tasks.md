# タスク: PUB400 実機での TN5250 拡張画面・プリンター検証

## テスト方針
- 既存 3 シナリオ（`anonymous` / `manual_signon` / `seeded_signon`）および `--self-check` の非退行を維持しつつ、新規 2 シナリオ（`enhanced_live` / `printer_live`）を単体契約試験と Linux・Windows 両 OS の PUB400 実測で検証する。
- 秘密ファイル（`.env.pub400-verification.local` 等）は読まずに環境プロバイダー経由で渡し、接続先・資格情報・装置名・実機画面本文を一切記録しない。

## タスク一覧

- [x] T1: `display_session_probe.rs`・`tn5250-session-live.py`・`test_tn5250_session_live.py` へ `enhanced_live` / `printer_live` シナリオと契約試験を実装
  - 対象: `crates/server/examples/display_session_probe.rs`, `scripts/tn5250-session-live.py`, `scripts/tests/test_tn5250_session_live.py`
  - 壊れ得る操作: 既存の `display_session_probe --self-check` および `anonymous` / `manual_signon` / `seeded_signon` レシート検証
  - 検証: `cargo build -p ts5250-server --example display_session_probe --offline --locked`、`target/debug/examples/display_session_probe --self-check`、`python3 -I scripts/tests/test_tn5250_session_live.py`
  AC: AC1, AC2

- [ ] T2: Linux および Windows ネイティブで PUB400 実機検証（`enhanced_live` / `printer_live`）を実行し、実測結果と制約を `task-results.md` へ記録
  - 対象: `.aidev/works/20261218-native-tn5250-pub400-live/task-results.md`（必要に応じ実測で判明したプローブ最小修正）
  - 壊れ得る操作: Linux/Windows 両 OS のネイティブ `display_session_probe` 実機接続・`SIGNOFF`・プリンター切断
  - 検証: 最小修正時は Linux `cargo build -p ts5250-server --example display_session_probe --offline --locked` および `python3 -I scripts/tests/test_tn5250_session_live.py` を再実行。環境プロバイダー経由で Linux `python3 -I scripts/tn5250-session-live.py --binary target/debug/examples/display_session_probe --scenario enhanced_live|printer_live --env-prefix PUB400 --password-level 3`、Windows `cargo.exe build -p ts5250-server --example display_session_probe --offline --locked` + `py -3 -I scripts/tn5250-session-live.py --binary <windows target>/display_session_probe.exe --scenario enhanced_live|printer_live --env-prefix PUB400 --password-level 3`、および Linux `aidev smoke`
  AC: AC1, AC2, AC3

- [ ] T3: 実測結果と先行独立レビューに基づき `docs/reference/t10-codebase-comparison.md` および進捗台帳を更新し、整合検査を通過させる
  - 対象: `docs/reference/t10-codebase-comparison.md`, `docs/migration/{progress.json,progress.md,snapshots/before-20261218-pub400-live.json}`
  - 壊れ得る操作: 進捗台帳の整合および既存経路の証拠
  - 検証: T1〜T2 完了時点で独立レビュー結果を `review.md` へ記録した後に `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py` を実行
  AC: AC4
