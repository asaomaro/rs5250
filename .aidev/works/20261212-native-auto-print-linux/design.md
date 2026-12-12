# Design — `20261212-native-auto-print-linux`

## 1. 設定契約と権限境界 (`crates/server/src/settings/shared.rs`, `crates/server/src/application/settings.rs`)
- `PrinterPolicy` に `#[serde(default)] pub auto_print_printer: Option<String>` を追加する。
  - 既存の `auto_pdf_directory: Option<PathBuf>` と `auto_print: bool` は維持し、既存 JSON 互換を保つ。
- `pub(crate) fn validate_printer_name(name: &str) -> bool`:
  - `1..=128` バイト、全文字が ASCII 英数字または `.` `_` `@` `-`（`[A-Za-z0-9._@-]`）、かつ先頭が `-` でないこと。
  - `PrinterPolicy::validate()` で `auto_print_printer` が `Some(name)` の場合に検証し、違反時は `SettingsError::InvalidTrustedSetting`（HTTP `400`）を返す。
- `crates/server/src/application/settings.rs` の共有スコープ解決:
  - `Scope::Shared` のときのみ、保存済み `PrinterPolicy` が `auto_print == true` かつ `auto_print_printer == Some(name)` の場合に `PrinterTarget.auto_print_printer = Some(name)` を設定する。
  - `Scope::Personal` および関連付け既定経路（`association.rs` 等）では常に `None`。
  - 共有ポリシー更新 API（`PUT /api/settings/printers/{session}/policy`）の既存認可（管理者・ローカル `200`、一般ユーザー `403`）を維持する。

## 2. Linux OS プリンター自動出力 (`crates/server/src/printer/os_print.rs`)
- 公開内部 API（`pub(super)`）:
  - `pub(super) const DEFAULT_PRINT_TIMEOUT: Duration = Duration::from_secs(30);`
  - `pub(super) fn effective_print_timeout() -> Duration`: 既定は `DEFAULT_PRINT_TIMEOUT`（30 秒）。結合試験向けに環境変数 `TS5250_AUTO_PRINT_TIMEOUT_MS` が正の整数として設定されている場合のみ `100..=30_000` ms の範囲にクランプして採用する（30 秒超への延長やタイムアウト無効化は不可）。
  - `pub(super) fn print_pdf_bytes(printer: &str, pdf_bytes: &[u8], cancelled: &AtomicBool, timeout: Duration) -> Result<(), OsPrintError>`
  - `pub(super) fn print_raw_bytes(printer: &str, raw_bytes: &[u8], cancelled: &AtomicBool, timeout: Duration) -> Result<(), OsPrintError>`
- 実行手順（`#[cfg(target_os = "linux")]`、共通ヘルパー `dispatch_lp(printer, bytes, ext, raw, cancelled, timeout)`）:
  1. `cancelled.load(Ordering::Acquire)` が `true` なら即座に `Err(OsPrintError::Cancelled)`。
  2. `settings::shared::validate_printer_name(printer)` を再確認（単一真実源による防御的チェック）。
  3. `bytes.is_empty()` なら `Err(OsPrintError::EmptyPayload)` で fail-closed。
  4. `std::env::temp_dir()` 配下に一意名（`rs5250-lp-<pid>-<seq>.<ext>`、`ext` は PDF=`pdf` / HPT=`prn`）で `OpenOptions::new().write(true).create_new(true).mode(0o600)` により一時ファイルを作成し、`TempFileGuard` RAII で包む。全バイト書込み後に `sync_all()` してファイルハンドルを閉じる。
  5. `Command::new("lp")` を起動:
     - PDF (`raw == false`): `["-d", printer, "--", tmp_path]`
     - HPT (`raw == true`): `["-d", printer, "-o", "raw", "--", tmp_path]`
     - `stdin(Stdio::null())`, `stdout(Stdio::null())`, `stderr(Stdio::null())`（子プロセス出力を完全に遮断）。
  6. 起動失敗（`NotFound` 等）は `Err(OsPrintError::SpawnFailed)`。
  7. 完了待機ループ（10ms 間隔の `try_wait()`）:
     - `Ok(Some(status))` かつ `status.success()` → `Ok(())`
     - `Ok(Some(_))`（非ゼロ終了）→ `Err(OsPrintError::NonZeroExit)`
     - `cancelled.load(Ordering::Acquire)` → `let _ = child.kill(); let _ = child.wait();` → `Err(OsPrintError::Cancelled)`
     - `started.elapsed() >= timeout` → `let _ = child.kill(); let _ = child.wait();` → `Err(OsPrintError::TimedOut)`
  8. 関数終了時に `TempFileGuard::drop` が必ず一時ファイルを削除する。
- 非 Linux プラットフォームでは `#[cfg(not(target_os = "linux"))]` で `Err(OsPrintError::UnsupportedPlatform)` を返し fail-closed とする（Windows 自動印刷は `T13.auto-print-windows` の範囲）。

## 3. プリンターセッション自動確定結線 (`crates/server/src/printer/{mod,report}.rs`)
- `ReportSummary` に `#[serde(skip_serializing_if = "Option::is_none")] pub(super) auto_print: Option<AutoPrintOutcome>` を追加する。
  - `AutoPrintOutcome { status: &'static str }`（`"printed"` または `"failed"` のみ。一時ファイルパスや子プロセス生出力は一切含めない）。
- `Report::prepare` の引数に `auto_print_printer: Option<String>` を追加し、タイムアウトには `os_print::effective_print_timeout()` を渡す:
  - `PrinterContent::Scs`: `is_eoj` かつ (`auto_pdf_target.is_some()` または `auto_print_printer.is_some()`) のとき、HTML レンダリングと並列の専用 `spawn_blocking` で `pdf::render_scs_pdf(&pdf_pages)` を 1 回だけ実行する。
    - `render_scs_pdf` が失敗した場合は、設定されている `auto_pdf` / `auto_print` をともに `"failed"` とし `lp` は起動しない。
    - `auto_pdf_target` が設定されている場合は `write_auto_pdf` を先に実行する。`write_auto_pdf` が失敗した場合は短絡して `lp` を起動せず、`auto_pdf = failed`・`auto_print = failed`（設定時）を返す（保存失敗時に不要な紙出力を行わない）。
    - `auto_pdf_target` が未設定または成功したうえで `auto_print_printer` が設定されている場合、`os_print::print_pdf_bytes(&printer, &bytes, &cancelled, timeout)` を実行し、成功なら `"printed"`、失敗なら `"failed"` を返す。
  - `PrinterContent::HostTransformed`: `auto_pdf` は常に `None`（既存仕様維持）。`is_eoj` かつ `auto_print_printer.is_some()` のとき、専用 `spawn_blocking` で `os_print::print_raw_bytes(&printer, &raw_bytes, &cancelled, timeout)` を実行する。
  - `PrinterJobEnd::Cleared`: `is_eoj == false` のため `auto_pdf`・`auto_print` ともに `None`。
- `crates/server/src/printer/mod.rs` の自動確定判定:
  - `auto_pdf` と `auto_print` の少なくとも一方が `Some` のとき自動確定対象となる。
  - 存在するすべての自動結果が成功（`auto_pdf` は `"written"`、`auto_print` は `"printed"`）の場合のみ `Choice::Written`、1 つでも `"failed"` があれば `Choice::Cancel` を `self.auto_decide(...)` へ渡す。
  - 既存の `pdf_cancelled`（`auto_cancelled` へ改名）を切断時および Drop 時に `true` にすることで、進行中の `lp` 子プロセスも確実に `kill` + `wait` 回収される。

## 4. 検証計画 (`crates/server/tests/auto_print.rs`)
合成 TN5250 プリンター対向 + 一時ディレクトリ内の合成 `lp` 実行ファイル（`PATH` およびタイムアウト検証時の `TS5250_AUTO_PRINT_TIMEOUT_MS=250` をテスト内 `ENV_LOCK` 下で直列設定）を使い、以下を結合検証する。
1. **権限境界・入力検証・個人スコープ非継承**（AC1）:
   - 管理者 `200`、一般ユーザー `403`、不正プリンター名（`""`, `"-p"`, `"bad name"`, `"a/b"`, `"prt\x07"`（制御文字）, 129 文字）`400`、個人スコープでは共有ポリシーが継承されず自動印刷されないこと。
2. **SCS (`Confirm`) PDF 自動印刷 & `HostTransformed` raw 自動印刷 & `Cleared` 非適用**（AC2）:
   - SCS: 合成 `lp` が `["-d", "lab-prt1", "--", "<tmp>.pdf"]` で呼ばれ、渡されたファイルが `%PDF-1.4`..`%%EOF` の有効 PDF であること、終了後に `<tmp>.pdf` が削除されていること、EOJ が `written` で返ること、HTTP 応答に一時パスが含まれないこと。
   - HPT: 合成 `lp` が `["-d", "lab-prt1", "-o", "raw", "--", "<tmp>.prn"]` で呼ばれ、渡されたファイルが生バイト列と完全一致すること、終了後に `<tmp>.prn` が削除されていること、EOJ が `written` で返ること。
   - `Cleared`: `lp` が呼ばれないこと。
3. **失敗・タイムアウト・取消・`lp` 不在・`auto_pdf` 併用片側失敗の fail-closed**（AC3）:
   - `lp` 非ゼロ終了（`exit 1`）→ `cancel` + `available=false` + 一時ファイルゼロ残留 + 子プロセス生出力非露出。
   - `lp` ハング（`TS5250_AUTO_PRINT_TIMEOUT_MS=250` 超過）→ 子プロセス `kill` + `wait` 回収 + `cancel` + `available=false` + 一時ファイルゼロ残留。
   - 取消（セッション切断で `cancelled` 発火）→ 実行中 `lp` 子プロセスを `kill` + `wait` 回収 + 一時ファイルゼロ残留。
   - `lp` 不在（空 `PATH`）→ `cancel` + `available=false`。
   - `auto_pdf_directory` + `auto_print_printer` 併用: 両成功 → `written`、`lp` 失敗 → `cancel` + `available=false`、`auto_pdf` 失敗（`0555` ディレクトリ）→ `lp` 未起動 + `cancel` + `available=false`。

## 5. 要件（AC）との対応
- AC1 → 1 節（`settings/shared.rs`, `application/settings.rs`）+ 4 節 1
- AC2 → 2 節・3 節（`printer/os_print.rs`, `printer/{mod,report}.rs`）+ 4 節 2
- AC3 → 2 節・3 節（`TempFileGuard`, タイムアウト/取消 `kill+wait`, `Stdio::null()`, fail-closed `Choice::Cancel`, 併用時短絡）+ 4 節 3
- AC4 → 4 節（`crates/server/tests/auto_print.rs`）+ `cargo test -j 2 -p ts5250-server --offline --locked` + `DISPLAY=:98 aidev smoke` + 独立最終レビュー + `docs/migration/progress.json` 更新
