# Requirements — `20261212-native-auto-print-linux`

## 目的
移行進捗台帳（`docs/migration/progress.json`）の `T13.auto-print-linux`（`linux x86_64`, 重み `1/28`: 「帳票を指定OSプリンターへ自動出力する」）が受入済みの状態になること。
具体的には、共有スコープのプリンター設定に指定された信頼済み OS プリンター名に対し、受信した TN5250 帳票（SCS およびホスト変換済み HPT）を Linux 上の `lp` コマンド経由で自動出力でき、権限境界・失敗/タイムアウト/取消時の fail-closed・子プロセス回収・一時ファイル回収・実パス非露出がすべて満たされている状態を達成する。

## 対象範囲
1. **共有スコープ限定の設定契約と権限境界 (`crates/server/src/application/settings.rs`, `crates/server/src/settings/shared.rs`)**:
   - 共有スコープ（`Scope::Shared`）の `PrinterPolicy` に `auto_print_printer: Option<String>`（既定 `None`）を追加し、`auto_print == true` かつ `auto_print_printer == Some(name)` のときに OS プリンター自動出力を有効化する。
   - 管理者またはローカルモードのみが設定・変更でき、一般ユーザーによる共有設定変更は `403` で拒否する。個人スコープ（`Scope::Personal`）からは自動印刷先を継承・指定できない。
   - プリンター名は 1〜128 文字の ASCII 安全文字（`[A-Za-z0-9._@-]`）のみを許可し、先頭 `-`（オプション注入）・空白・制御文字・空文字を `400` で拒否する。
2. **Linux OS プリンター自動出力モジュール (`crates/server/src/printer/os_print.rs`)**:
   - SCS 帳票（`Confirm`）は既存の純 Rust PDF 1.4 レンダラー（`printer/pdf.rs`）で PDF 化し、権限 `0600` の一時ファイル（`create_new(true)` + RAII 削除ガード）へ書き出したうえで `lp -d <printer> -- <tmp_file>` を実行する。
   - ホスト変換済み帳票（`HostTransformed`）は受信済み生バイト列をそのまま権限 `0600` の一時ファイルへ書き出し、`lp -d <printer> -o raw -- <tmp_file>` を実行する。`Cleared` 帳票は自動印刷しない。
   - 子プロセスは stdin / stdout / stderr をすべて `Stdio::null()` で遮断し（生出力をプロセス外や HTTP 応答へ取り込まない）、タイムアウトおよび取消フラグ（`AtomicBool`）を監視して超過・取消時は子プロセスを `kill` + `wait` で確実に回収する。
   - 正常完了・失敗・タイムアウト・取消のいずれの経路でも一時ファイルを確実に削除し、HTTP API 応答へ一時ファイルの実パスを露出しない。
3. **プリンターセッション自動確定結線 (`crates/server/src/printer/{mod,report,decision}.rs`)**:
   - 既存の `auto_pdf_directory` と整合させ、設定された自動出力（`auto_pdf_directory` および/または `auto_print_printer`）がすべて成功したときのみ `Choice::Written` で EOJ 応答する。
   - いずれか 1 つでも失敗・タイムアウト・取消となった場合は fail-closed で `Choice::Cancel`（`available=false`）を確定する。`HostTransformed` では `auto_pdf_directory` を非適用としつつ `auto_print_printer` を実行する。
4. **合成 TN5250 プリンター対向結合試験・回帰確認・台帳反映 (`crates/server/tests/auto_print.rs`, `aidev smoke`, `docs/migration/progress.json`)**:
   - 合成 TN5250 プリンター対向および合成 `lp` 実行ファイルを用いて、権限境界（403/200・不正プリンター名 400・個人スコープ非継承）、SCS PDF 自動印刷、HPT raw 自動印刷、失敗・タイムアウト・取消（セッション切断による取消フラグ発火）・`lp` 不在時の fail-closed（`cancel` + `available=false` + 子プロセス回収 + 一時ファイルゼロ残留 + 実パス非露出）、および `auto_pdf_directory` との併用を結合検証する。
   - `cargo test -j 2 -p ts5250-server --offline --locked` および既存の `DISPLAY=:98 aidev smoke` を通過し、独立最終レビュー承認後に `docs/migration/progress.json` の `T13.auto-print-linux` を受入済みへ更新する。

## 対象外（未検証として明記）
- Windows OS プリンター自動印刷（`T13.auto-print-windows`）
- 実 CUPS サーバー・物理プリンターでの紙出力および実 IBM i ホスト接続
- 既存の `auto_pdf_directory` 契約の破壊的変更

## 受け入れ基準（AC）
- [ ] AC1: （権限境界とプリンター名検証）`auto_print_printer` は共有スコープ（管理者・ローカル）の `PrinterPolicy` でのみ設定でき、一般ユーザーの変更は `403`、不正なプリンター名（空文字・先頭 `-`・空白・制御文字・許可文字 `[A-Za-z0-9._@-]` 以外・128 文字超）は `400` で拒否され、個人スコープでは継承・設定されない。
- [ ] AC2: （SCS PDF および HPT raw の Linux `lp` 自動出力）`auto_print == true` かつ `auto_print_printer == Some(name)` のとき、`Confirm` 帳票では有効な PDF 1.4 を生成して `lp -d <printer> -- <tmp_file>` へ渡し、`HostTransformed` 帳票では生バイト列を `lp -d <printer> -o raw -- <tmp_file>` へ渡して正常完了時に `Choice::Written` で EOJ 応答し、`Cleared` 帳票では実行しない。
- [ ] AC3: （失敗・タイムアウト・取消時の fail-closed と後片付け）`lp` の非ゼロ終了、タイムアウト超過、取消フラグ発火（いずれも子プロセス `kill` + `wait` 回収）、`lp` 不在、および `auto_pdf_directory` 併用時の片側失敗において fail-closed で `Choice::Cancel`（`available=false`）を返し、全経路で一時ファイルが残留せず HTTP 応答へ一時ファイルの実パスや子プロセス生出力を露出しない。
- [ ] AC4: （結合検証・回帰確認・台帳更新）`crates/server/tests/auto_print.rs`、`cargo test -j 2 -p ts5250-server --offline --locked`、および既存の `DISPLAY=:98 aidev smoke` を通過し、独立最終レビュー承認後に `docs/migration/progress.json` の `T13.auto-print-linux` を受入済みへ更新できる。
