# Design — `20261212-native-auto-pdf-linux`

## 1. 方針
- 新規外部 crate なし（`--offline --locked`）、Node.js 実行依存なし、既存 API の後方互換維持（`auto_pdf` フィールドは `Option` + `skip_serializing_if = "Option::is_none"`）。
- `auto_pdf_directory` は `Scope::Shared` の `SettingsStore::shared_printer_policy` からのみ解決し、個人スコープには一切適用しない。
- API レスポンス・エラー・ログにサーバー側の実フルパスを一切露出しない（ベース名と固定分類のみ）。

## 2. 純 Rust PDF 1.4 レンダリングと安全な原子的書込み（`crates/server/src/printer/pdf.rs`）

### 2.1 PDF 1.4 生成 (`render_scs_pdf(pages: &[LogicalPage]) -> Result<Vec<u8>, PdfError>`)
- 制限: 最大 256 ページ、最大出力サイズ `MAX_PDF_BYTES = 4 * 1024 * 1024`（4 MiB）。ページ／行を書き出す途中で増分チェックし、上限超過時は巨大バッファを確保せず即 `Err(PdfError::TooLarge)` を返す。
- 空ページ配列の場合は 1 ページの空ページを生成する。
- 各 `LogicalPage` を A4 縦/横（`cols > 80` なら横向き `842 x 595 pt`、それ以外は縦向き `595 x 842 pt`）の標準 Type1 `/Courier` ページへレンダリングする:
  - 各行テキストは PDF 文字列リテラル `( ... )` へ安全にエスケープ（`\`, `(`, `)` をエスケープ、印字可能 ASCII `0x20..=0x7E` はそのまま、非 ASCII・制御文字は `?` へ置換し 1 行最大 256 文字に制限）。
  - オブジェクト構成: `1 0 obj` (`/Catalog`), `2 0 obj` (`/Pages`), `3 0 obj` (`/Font /Type1 /BaseFont /Courier`), 以降はページごとに `(Page, Contents)` の 2 オブジェクト。
  - 各オブジェクトの正確なバイトオフセットを記録して `xref` テーブル、`trailer << /Size N /Root 1 0 R >>`、`startxref <offset>`、`%%EOF` を出力する。

### 2.2 信頼済みディレクトリ検証と非上書き原子的公開 (`write_auto_pdf(dir: &Path, session_id: &str, job_id: u64, pdf: &[u8], cancelled: &AtomicBool) -> Result<String, PdfError>`)
1. **ディレクトリ検証（出力時に毎回実施）**:
   - `dir.is_absolute()` かつ `Component::ParentDir` / `Component::CurDir` を含まないこと。
   - `fs::symlink_metadata(dir)` が非シンボリックリンクのディレクトリであること（不在・通常ファイル・symlink は即拒否）。
   - `fs::canonicalize(dir)? == dir` が成立すること（親経路に symlink が含まれる場合も fail-closed で拒否する。正の試験で `temp_dir` を使う場合は基準ディレクトリを事前に `canonicalize` する）。
2. **一時ファイル書込み＋非上書き原子的公開＋取消検査**:
   - 一時ファイル作成前に `cancelled.load(Ordering::SeqCst)` を確認し、取消済みなら即 `Err(PdfError::Cancelled)`。
   - 一時ファイル名 `.rs5250-pdf-tmp-<pid>-<seq>.part` を `dir` 内に `OpenOptions::new().write(true).create_new(true)` で作成（`O_CREAT | O_EXCL` により一時葉名の既存ファイル・symlink 追従を防ぐ；親ディレクトリ自体は管理者専用の信頼済みディレクトリ前提）。
   - RAII ガード（`TempFileGuard`）で `Drop` 時に未削除の一時ファイルを必ず `remove_file` する。
   - `write_all(pdf)` + `sync_all()` を実行し、完了後に再度 `cancelled.load(Ordering::SeqCst)` を確認する（切断・停止後に PDF が公開される競合を防ぐ）。
   - 最終ファイル名候補: `<sanitized_session_id>-job-<job_id>.pdf`（既存衝突時は `-1`, `-2`, ... 最大 99 まで試行）。
   - `fs::hard_link(&tmp, &dest)` で原子的に公開し（既存ファイルがあれば `ErrorKind::AlreadyExists` で次候補へ進み、**既存ファイルを決して上書きしない**）、成功後に一時名を削除する。
   - 成功時はベース名（`String`, 例 `"prt1-job-1.pdf"`）だけを返す（実フルパスは返さない）。

## 3. プリンター実行系・EOJ 結線（`crates/server/src/application/settings.rs` + `crates/server/src/printer/{mod,report,decision}.rs`）

### 3.1 `Prepared` への `auto_pdf_directory` 受け渡し
- `crates/server/src/printer/mod.rs`: `Prepared` に `pub(crate) auto_pdf_directory: Option<PathBuf>` を追加し、`Entry` へ保持する。
- `crates/server/src/application/settings.rs`: `SettingsApi::prepare_saved_printer`（`resolve_printer` および `SettingsApi::prepare_display` の共通経路）で、`selected.scope == Scope::Shared` の場合のみ `store.shared_printer_policy(actor, &session.id)` から `auto_pdf_directory` を取得して `Prepared.auto_pdf_directory` へ設定する（個人スコープは常に `None`）。

### 3.2 `Report::prepare`・独立 `spawn_blocking`・`Entry::auto_decide` の不変条件
- `ReportSummary` に以下を追加する:
  ```rust
  #[derive(Clone, Serialize)]
  pub(super) struct AutoPdfOutcome {
      pub(super) status: &'static str, // "written" | "failed"
      #[serde(skip_serializing_if = "Option::is_none")]
      pub(super) filename: Option<String>,
  }
  ```
  `ReportSummary.auto_pdf: Option<AutoPdfOutcome>`（`#[serde(skip_serializing_if = "Option::is_none")]`）。
- 適用条件と分離実行:
  - `auto_pdf_directory` が `Some(dir)` かつ `PrinterContent::Scs { .. }` かつ `job.decoded.end == PrinterJobEnd::EndOfJob` のときだけ自動 PDF 出力を実行する。
  - `PrinterContent::HostTransformed` や `PrinterJobEnd::Cleared` では自動 PDF 出力を行わず `auto_pdf: None` とする。
  - `render_scs_pdf` + `write_auto_pdf` は HTML 用の `rendering` セマフォおよび 2 秒タイムアウトとは**独立した専用 `spawn_blocking`** で実行し、`Arc<AtomicBool>` の取消フラグ（`stopping` / `expire_unclaimed` 発火時に `true` を立てる）を渡す。これによりタイムアウトによるスプリットブレインや切断後の遅延公開を防ぐ。
  - `PrinterOutputPolicy::Capture`（`PrinterJobReply::Flushed`）でも `EndOfJob` の SCS 帳票は自動 PDF 出力を行い、`auto_pdf` に `written` / `failed` を記録する（追加 EOJ 応答は送らない）。
  - `PrinterOutputPolicy::Confirm`（`PrinterJobReply::Awaiting(token)`）の場合の競合・認可不変条件:
    1. `current.retain(report)` を呼ぶ**前**に `report.token.take()` で `token` を取り出す（`report.token` を `None` にすることで手動 HTTP `enqueue` との競合を構造的に排除し、`enqueue` は `Stale` になる）。
    2. 同じ `self.state` ロック内で `current.retain(report)` を行い、同時に `current.held_job = Some(job_id)`・`current.busy = Some(self.creator.grant())` を設定する（`Registry::force_effects` の対象に含める）。
    3. `self.auto_decide(authority, session, job_id, token, choice).await` を実行する（`auto_pdf` 成功時は `Choice::Written`、失敗時は `Choice::Cancel`）。
    4. `auto_decide` は既存 `decide()` と同じ `session.submit_guarded(token, choice.into(), || entry.admit_decision(&authority, &creator, job_id))`・`stopping => session.close().await`・`state.finish_decision(receipt)` を共有し、作成者 grant 取消済みの場合はワイヤーへ EOJ 応答を出さず fail-closed とする。

## 4. 検証計画
- **T1（`crates/server/src/printer/pdf.rs` + `report.rs` + `mod.rs` + `decision.rs` + `application/settings.rs` 実装 + 単体試験）**:
  - `pdf.rs` 単体試験: 有効な `%PDF-1.4` / `xref` / `%%EOF` 構造・ページテキスト・エスケープ・4 MiB 超過拒否・`hard_link` 非上書き連番・symlink ディレクトリ拒否・不在パス拒否・通常ファイルパス拒否・読取専用ディレクトリ (`0555`) 拒否＋一時ファイル非残存・`cancelled` フラグ成立時の非公開。
  - `cargo fmt -p ts5250-server -- --check` + `cargo test -j 2 -p ts5250-server --lib printer --offline --locked` + T1 独立 `taskcheck`。
- **T2（合成 TN5250 プリンター対向結合試験 `crates/server/tests/auto_pdf.rs` + `aidev smoke`）**:
  1. 権限境界とスコープ分離: 認証モードで一般ユーザーが `PUT /api/settings/printer-policy/{id}` を呼ぶと `403 Forbidden`、管理者は `200 OK`。個人スコープのプリンターセッションは共有 `auto_pdf_directory` を継承しない。
  2. 正常自動 PDF 出力（`Confirm` ポリシー）: 共有プリンター起動 → 合成 TN5250 プリンター対向が SCS ジョブ＋EOJ 送信 → 信頼済みディレクトリへ有効な `%PDF-1.4`（本文＋`%%EOF`）が自動出力され、ホストへ正の EOJ 確認応答が届き、`GET /api/printers/{handle}` が `auto_pdf.status == "written"`・ベース名のみ（実フルパス非露出）・`judgment == "written"` を返す。2 件目送信時も 1 件目を上書きせず別ファイルで保存。
  3. 失敗時 fail-closed（読取専用 `0555` ディレクトリ・シンボリックリンク先・不在ディレクトリ）: `auto_pdf.status == "failed"`、部分 PDF ゼロ、実フルパス非露出、ホストへ誤った正応答を送らず取消応答（`judgment == "cancelled"`）。
  4. 非適用ジョブ（`HostTransformed` / `Cleared`）では `auto_pdf` が設定されず PDF を出力しないこと、およびプリンター切断後にロック・部分ファイルが残らないこと。
  - `cargo test -j 2 -p ts5250-server --offline --locked` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検。
- **T3（独立最終レビュー・台帳更新）**:
  - 独立最終 `review` → `docs/migration/snapshots/before-20261212-auto-pdf-linux.json` 保存 → `docs/migration/progress.json` の `T13.auto-pdf-linux` を受入済みへ更新 → `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`。
