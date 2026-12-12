# Tasks: 20261212-native-auto-pdf-linux

## 方針・順序
T1（`crates/server/src/printer/pdf.rs` の純 Rust PDF 1.4 生成・ディレクトリ検証・非上書き原子的公開・取消検査・単体試験、および `printer/{mod,report,decision}.rs`・`application/settings.rs` への `auto_pdf_directory` / `auto_decide` 結線 + T1 独立 `taskcheck`）、T2（合成 TN5250 プリンター対向結合試験 `crates/server/tests/auto_pdf.rs` + `cargo test -j 2 -p ts5250-server --offline --locked` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検）、T3（独立最終 `review` 後に前回スナップショット保存と `T13.auto-pdf-linux` 進捗台帳更新）の 3 タスクで直列に実装・検証・commit/push する。

## 実装タスク
- [x] T1: `crates/server/src/printer/pdf.rs`（増分上限チェック付き純 Rust PDF 1.4 生成、`canonicalize(dir) == dir` 非 symlink ディレクトリ検証、`create_new` + `sync_all` + `hard_link` 非上書き原子的公開、`TempFileGuard` RAII、取消フラグ検査、単体試験）を新設し、`crates/server/src/application/settings.rs` と `crates/server/src/printer/{mod,report,decision}.rs` へ `auto_pdf_directory` 解決・専用 `spawn_blocking`・`Entry::auto_decide` を結線し、`cargo fmt -p ts5250-server -- --check`・`cargo test -j 2 -p ts5250-server --lib printer --offline --locked`・T1 独立 `taskcheck` を完了する。
      対象: `crates/server/src/printer/pdf.rs`, `crates/server/src/printer/report.rs`, `crates/server/src/printer/decision.rs`, `crates/server/src/printer/mod.rs`, `crates/server/src/application/settings.rs`
      依存: なし
      AC: AC1, AC2, AC3
- [ ] T2: 合成 TN5250 プリンター対向結合試験 `crates/server/tests/auto_pdf.rs`（権限境界 403/200・個人スコープ非継承・`Confirm` 正常自動 PDF 出力と連番非上書きと正 EOJ 応答と実パス非露出・読取専用 `0555`/symlink/不在ディレクトリの fail-closed と部分ファイルゼロと取消応答・`HostTransformed`/`Cleared` 非適用・切断後クリーンアップ）を追加し、`cargo test -j 2 -p ts5250-server --offline --locked`・`DISPLAY=:98 aidev smoke`・独立 `cross` 点検を完了する。
      対象: `crates/server/tests/auto_pdf.rs`
      依存: T1
      AC: AC1, AC2, AC3, AC4
- [ ] T3: T1〜T2 の実装・結合検証・独立点検および独立最終 `review` を完了したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T13.auto-pdf-linux` のみを受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる。
      対象: `docs/migration/snapshots/before-20261212-auto-pdf-linux.json`, `docs/migration/progress.json`, `docs/migration/progress.md`
      依存: T2
      AC: AC4

## 変更と検証の対応
- T1: `cargo fmt -p ts5250-server -- --check` + `cargo test -j 2 -p ts5250-server --lib printer --offline --locked` + T1 独立 `taskcheck`
- T2: `cargo test -j 2 -p ts5250-server --offline --locked` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検
- T3: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
