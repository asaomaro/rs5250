# Research — `20261212-native-auto-pdf-linux`

## 既存資産の直接確認結果
1. **信頼済みプリンターポリシー (`crates/server/src/settings/{shared,store}.rs`, `application/settings.rs`)**:
   - `PrinterPolicy { auto_pdf_directory: Option<PathBuf>, auto_print: bool }` が実装済み。
   - `SettingsStore::shared_printer_policy(&actor, &session_id)` / `set_shared_printer_policy` が `GET/PUT/DELETE /api/settings/printer-policy/{id}` に公開済みで、`Scope::Shared` の編集権限（`Local` / `Administrator` のみ、一般ユーザーは `403 Forbidden`）を強制している。
   - `PrinterPolicy::validate` は `auto_pdf_directory` が絶対パス・1024 バイト以下・制御文字なしであることを検証済み。
2. **SCS ページモデルとプリンター実行系 (`crates/scs/src/model.rs`, `crates/server/src/printer/{mod,report,decision}.rs`)**:
   - `PrinterContent::Scs { pages: Vec<LogicalPage>, truncated_tail, .. }` が `LogicalPage { rows, cols, lines: Vec<String>, .. }` を提供する。
   - `Report::prepare(job, rendering)` は非同期の `spawn_blocking`（`rendering` セマフォ + 2 秒タイムアウト）で SCS HTML を生成しており、同じ枠内で純 Rust PDF 1.4 レンダリングと信頼済みディレクトリへの非上書き原子的書込みを実行できる。
   - `decision.rs` の `session.submit_guarded(token, choice.into(), ...)` が EOJ 確認応答（`Choice::Written` / `Choice::Cancel`）の原子的送信と `Receipt` 記録を担っている。
3. **非上書き原子的公開（Linux）**:
   - POSIX `rename` は既存ファイルを黙って上書きするため、一時ファイル（`create_new(true)` + `write_all` + `sync_all`）を書いた後に `std::fs::hard_link(&tmp, &dest)`（既存なら `AlreadyExists` で衝突回避）+ `std::fs::remove_file(&tmp)` を使うことで、既存ファイルを一切上書きせずに原子的に公開できる。
