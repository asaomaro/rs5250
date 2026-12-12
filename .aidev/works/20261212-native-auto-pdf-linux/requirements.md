# Requirements — `20261212-native-auto-pdf-linux`

## 目的
移行進捗台帳（`docs/migration/progress.json`）の `T13.auto-pdf-linux`（`linux x86_64`, 重み `1/28`: 「帳票を信頼済み保存先へ自動PDF出力する」）を受入基準まで実装・検証する。
既存の信頼済みプリンターポリシー（`SettingsStore::printer_policy` / `PUT /api/settings/printer-policy/{id}`, `PrinterPolicy::auto_pdf_directory`）とネイティブ TN5250 プリンター実行系（`crates/server/src/printer/`）を結線し、新規外部 crate や Node.js 依存なしに SCS 帳票を純 Rust PDF 1.4 として信頼済みディレクトリへ原子的自動出力する。

## 対象範囲
1. **権限・信頼境界**:
   - `auto_pdf_directory` は共有スコープ（`Scope::Shared`）の `PrinterPolicy` からのみ解決する（`Local` または `Administrator` のみが設定可能、一般ユーザーは `403 Forbidden`）。個人スコープのプリンターセッションには自動 PDF 出力先を適用しない。
   - 出力時にも保存先ディレクトリを再検証し、存在しないパス・ディレクトリでないパス・シンボリックリンク先を拒否する（fail-closed）。
   - API レスポンス（`GET /api/printers/{handle}`）やログにサーバー上の実フルパスを露出しない（ベース名と固定分類 `written` / `failed` のみ）。
2. **純 Rust PDF 1.4 レンダリングと原子的書込み**:
   - `ts5250_scs` のデコード済み `Vec<ScsPage>` を、新規外部 crate なしの純 Rust PDF 1.4（`%PDF-1.4` ヘッダー、ページ別コンテンツストリーム、正確な `xref` 表、`%%EOF` トレーラー、サイズ上限付き）へ変換する。
   - 保存先ディレクトリ内で一意な一時ファイル（`create_new(true)`）へ全バイトを書き `sync_all()` したのち、既存ファイルを上書きしない一意な `.pdf` ファイル名へ原子的 `rename` する。失敗時は一時ファイルを確実に削除し、部分ファイルや破損 PDF を残さない。
3. **EOJ 確認・失敗・取消の整合**:
   - `PrinterOutputPolicy::Confirm` で自動 PDF 出力が成功した場合はホストへ正の確認応答（`written`）を返し、失敗した場合は誤って `written` を返さず取消（`cancel`）として扱い `auto_pdf.status = "failed"` を記録する。
   - プリンター切断・停止時は進行中の書込みや未完了データを安全に破棄し、部分 PDF を残さない。
   - `HostTransformed`（非 SCS の不透明バイト列）ジョブには PDF 変換を行わず既存挙動を維持する。

## 対象外（未検証として明記）
- Windows 環境での検証（`T13.auto-pdf-windows`）
- OS プリンターへの自動印刷（`T13.auto-print-linux`）
- 日本語 CJK 埋め込みフォント（現行は ASCII/SBCS Type1 `/Courier` ベース＋非 ASCII の安全な置換またはエスケープで有効な PDF 1.4 を生成する）
- 実 IBM i ホストとの実機結合検証

## 受け入れ基準（AC）
- [ ] AC1: （権限・信頼済み保存先境界）`PUT /api/settings/printer-policy/{id}` は管理者／ローカルのみ許可し一般ユーザーを `403` で拒否する。共有プリンター起動時にのみ `auto_pdf_directory` を解決し、シンボリックリンク・不在・非ディレクトリを出力時に拒否する。API 応答・ログに実フルパスを露出しない。
- [ ] AC2: （純 Rust PDF 1.4 生成と原子的出力）SCS 帳票が `%PDF-1.4`〜`%%EOF` の有効な PDF として信頼済みディレクトリへ原子的に保存され、既存ファイルと衝突せず、ページ本文が PDF 内に含まれる。`Confirm` ポリシー時は成功時に正の EOJ 応答（`written`）を返す。
- [ ] AC3: （失敗・取消・切断の保全）読取専用ディレクトリ（`0555`）・シンボリックリンク先では fail-closed で `auto_pdf.status == "failed"` となり部分 PDF を残さず、ホストへ誤った `written` 応答を送らない。切断・取消時も部分 PDF やロックを残さない。
- [ ] AC4: （結合検証・Node 非依存・台帳更新）単体試験および合成 TN5250 プリンター対向結合試験（`crates/server/tests/auto_pdf.rs`）、`cargo test -j 2 -p ts5250-server --offline --locked`、`DISPLAY=:98 aidev smoke` を通過し、独立最終レビュー後に `T13.auto-pdf-linux` を受入済みへ更新する。
