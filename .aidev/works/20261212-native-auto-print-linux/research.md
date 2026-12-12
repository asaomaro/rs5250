# Research — `20261212-native-auto-print-linux`

## 調査対象と事実確認

### 1. 移行元 `../ts5250/packages/server/src/printer-output.ts` の仕様
- Linux/macOS の自動印刷は `lp -d <printer> <file>`（SCS 帳票は PDF 化して渡す）、ホスト変換済み（`rawPrint`）は `lp -d <printer> -o raw <file>` を実行する。
- `lp` 実行にはタイムアウト（`PRINT_TIMEOUT_MS`）を設け、返らない場合は子プロセスを強制終了し失敗扱いとする。
- `autoPdfDir` と `autoPrint` はともにサーバー側プロファイル（信頼済み共有設定）由来のみとし、ブラウザ直指定を受けない。

### 2. 現行 Rust 実装 (`crates/server/src/`) の構造
- **`crates/server/src/settings/shared.rs`**:
  - `PrinterPolicy` は既に `pub auto_pdf_directory: Option<PathBuf>` と `pub auto_print: bool` を持ち、`#[serde(deny_unknown_fields)]` である。
  - 既存試験（`crates/server/tests/server.rs:785`, `crates/server/src/settings/store.rs:828`）が `auto_print_printer` を含まない JSON を送るため、`#[serde(default)] pub auto_print_printer: Option<String>` として追加すれば既存契約を壊さずに拡張できる。
- **`crates/server/src/application/settings.rs`**:
  - `Scope::Shared` の場合のみ `SettingsStore::printer_policy` からポリシーを解決しており、`Scope::Personal` には継承されない。
  - 共有ポリシー更新 API は管理者またはローカルモードに限定され、一般ユーザーは `403` で拒否される。
- **`crates/server/src/printer/{mod,report,decision,pdf}.rs`**:
  - `printer/pdf.rs` は純 Rust PDF 1.4 生成（`render_scs_pdf`, 256 ページ / 4 MiB 上限）および `TempFileGuard` RAII を持つ。
  - `printer/report.rs` は `Report::prepare` で `tokio::join!` により HTML レンダリングと独立した `spawn_blocking` で自動出力を実行し、`ReportSummary` に安全な要約のみを載せる。
  - `printer/mod.rs` は `Report::prepare` 後に `auto_choice` を決定し、`self.auto_decide(authority, session, job_id, token, choice)` で `Choice::Written` / `Choice::Cancel` を確定する（切断時は `cancelled: Arc<AtomicBool>` を `true` にして後続処理を中断）。
  - `crates/server/src/printer/mod.rs` の `PrinterTarget` に `auto_print_printer: Option<String>` を追加すれば、既存の `auto_pdf_directory` と同じ経路でセッションへ渡せる。

### 3. Linux 環境での `lp` 実行とテスト境界
- 本番実行時は `Command::new("lp")` を `--` セパレーター付き（`-d <printer> -- <tmp_file>` または `-d <printer> -o raw -- <tmp_file>`）で起動し、stdin/stdout/stderr をすべて `Stdio::null()` に閉じる。
- 一時ファイルは `std::env::temp_dir()` 配下に `OpenOptions::new().write(true).create_new(true).mode(0o600)` で作成し、`TempFileGuard` RAII で正常・異常・タイムアウト・取消の全経路で確実に削除する。
- コンテナ環境には実 CUPS サーバーがないため、結合試験（`crates/server/tests/auto_print.rs`）では合成 TN5250 プリンター対向と一時ディレクトリに配置した合成 `lp` 実行ファイル（`PATH` で解決、またはテスト専用環境変数なしの純粋な `PATH` 差し替え / `ENV_LOCK` 直列化）を用いて、実プロセス起動・引数・入力ファイル内容・タイムアウト kill/wait・異常終了・`lp` 不在・一時ファイル回収を結合検証する。
