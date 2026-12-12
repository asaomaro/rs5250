# Review — `20261212-native-auto-pdf-linux`

- **独立最終レビュアー**: `3cc424e9-89d0-4585-9941-8b931eab944a`（Independent Final Auto-PDF Reviewer, `research`）
- **対象 HEAD**: `2ca069920bc8f34ad4ffa1030e9ee54c670ff532` (`feature/native-auto-pdf-linux`)
- **判定**: `VERDICT: APPROVED` (`MUST: 0 / SHOULD: 0 / NIT: 1`)

## タスク点検ログ
- T1 (`baef1dd2-6de4-4fd6-8a6e-812655f0ccf9`, `PASS`, MUST 0 / SHOULD 0 / NIT 1): `TempFileGuard::new` を `create_new` オープン成功後へ移動し再テスト通過。
- cross (`eb0a84e9-1457-4959-b12e-7e42082f4b0c`, `PASS`, MUST 0 / SHOULD 1 / NIT 1): Test 2 に `last_decision.decision == "written"` 検証を追加し再テスト通過。

## 確認結果
- **AC1**: `PUT /api/settings/printer-policy/{id}` の管理者/ローカル限定（一般ユーザー `403`）、`Scope::Shared` のみでの `auto_pdf_directory` 解決、`validate_trusted_dir`（`canonicalize(dir) == dir` + 非 symlink）、API/ログの実パス非露出を確認。
- **AC2**: 純 Rust PDF 1.4 生成（`%PDF-1.4` / `/Courier` / `xref` / `%%EOF` / 256 ページ・4 MiB 増分上限）、`create_new` + `sync_all` + `hard_link` 非上書き連番公開、`Confirm` 成功時の正 EOJ 確認（`written`）を確認。
- **AC3**: 読取専用 `0555`・symlink・不在ディレクトリの fail-closed（`auto_pdf.status == "failed"`, `filename` なし, 部分ファイルゼロ, `Choice::Cancel` による `cancelled` / `available=false`）、`HostTransformed`/`Cleared` 非適用、切断・取消時の `pdf_cancelled` と `TempFileGuard` クリーンアップを確認。
- **AC4**: `cargo test -p ts5250-server --offline --locked` (145 passed)・`DISPLAY=:98 aidev smoke` (19 本)・新規 crate ゼロ・Node 非依存・未検証範囲（Windows/自動印刷/CJK 埋め込みフォント/実機）の明記と `AGENTS.md` 遵守を確認。
- **NIT-1**: `PrinterJobEnd::Cleared` 非適用は `report.rs` の `is_eoj` ガードで担保済み（非ブロッキング）。
