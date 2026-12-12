# Requirements — `20261212-native-server-windows-t13`

## 目的
移行進捗台帳（`docs/migration/progress.json`）における Windows x86_64 のサーバー・CLI/TUI・自動印刷経路（`T13.auto-pdf-windows`, `T13.cli-tui-windows`, `T13.auto-print-windows`）について、Windows 固有のソケット/シグナル試験の整合修正および Windows ネイティブ Win32 Spooler API（`winspool.drv`）による OS 自動印刷実装を整備し、native Windows x86_64 MSVC 環境で全結合試験と独立最終レビューを通過させる。

## 対象範囲
- 対象経路:
  - `T13.auto-pdf-windows`（重み `1/28`）
  - `T13.cli-tui-windows`（重み `1/28`）
  - `T13.auto-print-windows`（重み `1/28`）
- 対象 OS / アーキテクチャ: Windows x86_64 MSVC（Linux 回帰なしを併せて検証）
- 変更・追加対象:
  - `crates/server/src/printer/os_print.rs`（Windows ネイティブ `winspool.drv` 自動印刷ディスパッチ、有界チャンク書込み、取消・期限切れ時の `AbortPrinter`、RAII `ClosePrinter` ガード、単体試験）
  - `crates/server/tests/auto_print_windows.rs`（Windows 向け自動印刷結合試験: 管理者権限境界、不正プリンター名拒否、実 `winspool.drv` 存在しないプリンターでの fail-closed 失敗・早期 EOJ ACK 抑止、`auto_pdf` 失敗時の短絡）
  - `crates/server/tests/auto_pdf.rs`（Windows `TcpListener::accept` の非ブロッキング継承対策 `set_nonblocking(false)`）
  - `crates/server/tests/tui.rs`（Windows 向け `CREATE_NEW_PROCESS_GROUP` + `GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT)` クリーン終了試験）
  - `crates/server/src/tui.rs`（Windows 向け未使用 import / field 警告解消）
  - `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/snapshots/before-20261212-server-windows-t13.json`
- 対象外:
  - 物理プリンターやユーザーの実環境プリンター（Brother / OneNote 等）への実紙出力
  - Windows ConPTY インタラクティブ端末エミュレーションの拡張（既存 `ts5250-server tui` の接続・描画・秘匿・入力・切断・EOF/BrokenPipe/シグナル終了・TLS fail-closed が対象）
  - 実 IBM i ホスト接続

## 受け入れ基準（AC）

- [ ] AC1: （`T13.auto-pdf-windows` 結合検証）`crates/server/tests/auto_pdf.rs` の Windows ソケット非ブロッキング継承を修正し、native Windows MSVC で `cargo.exe test -p ts5250-server --test auto_pdf --offline --locked` の全 2 試験（有効 PDF 非上書き保存・明示 EOJ 確認、管理者ポリシー権限境界・個人スコープ分離）が通過すること。
- [ ] AC2: （`T13.cli-tui-windows` 結合検証）`crates/server/tests/tui.rs` のシグナル終了試験を Windows ネイティブ `CTRL_BREAK_EVENT` に対応させ（Linux `/bin/kill -TERM` は維持）、`crates/server/src/tui.rs` の Windows 警告を解消したうえで、native Windows MSVC で `cargo.exe test -p ts5250-server --test tui --offline --locked` の全 4 試験（TN5250 接続/描画/秘匿/入力/Ctrl-Q 切断、ヘルプ/誤種別/ビジー状態、TLS fail-closed/到達不能、シグナル/EOF/BrokenPipe/ホスト切断のクリーン終了）が通過すること。
- [ ] AC3: （`T13.auto-print-windows` 実装・単体試験・結合試験）`crates/server/src/printer/os_print.rs` に Windows ネイティブ Win32 `winspool.drv`（`OpenPrinterW`, `StartDocPrinterW`, `StartPagePrinter`, `WritePrinter`, `EndPagePrinter`, `EndDocPrinter`, `AbortPrinter`, `ClosePrinter`）による PDF / RAW 自動印刷ディスパッチを実装し、単体試験で正常完了経路（PDF / RAW 別の文書名・`RAW` データ型指定および `OpenPrinterW`→`StartDocPrinterW`→`StartPagePrinter`→`WritePrinter`→`EndPagePrinter`→`EndDocPrinter`→`ClosePrinter` の呼出順と全バイト書込み）・プリンター名検証・空ペイロード拒否・有界チャンク書込み・取消/期限切れ時 `AbortPrinter`・RAII クローズ・実 `OpenPrinterW` 存在しないプリンター拒否を検証し、さらに `crates/server/tests/auto_print_windows.rs` により native Windows MSVC で管理者権限境界・不正プリンター名拒否・実 `winspool.drv` 失敗時の fail-closed（早期 EOJ ACK なし）・`auto_pdf` 失敗短絡が通過すること。
- [ ] AC4: （Linux 非回帰・両 OS ビルド整合）Linux 上で `cargo test -j 2 -p ts5250-server --offline --locked`（`auto_pdf`, `tui`, `auto_print` 含む）および `DISPLAY=:98 aidev smoke` が回帰なく通過し、Windows MSVC ビルドで `ts5250-server` の警告・失敗がゼロであること。
- [ ] AC5: （証跡・独立最終レビュー・台帳更新）対象 HEAD・コマンド・終了結果・未確認範囲を `task-results.md` および `test-result.md` に記録し、独立最終レビュー承認後に前回スナップショットを保存して `docs/migration/progress.json` の `T13.auto-pdf-windows`, `T13.cli-tui-windows`, `T13.auto-print-windows` を受入済みへ更新し、`migration-progress.py --write` / `--check` および `test_migration_progress.py` を通過させること。
