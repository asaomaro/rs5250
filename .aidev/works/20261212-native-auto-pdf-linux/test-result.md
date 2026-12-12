# Test Result — `20261212-native-auto-pdf-linux`

- **対象 HEAD**: `2ca0699` (`feature/native-auto-pdf-linux`, T1 `72242c3` + T2 `2ca0699`)
- **対象経路**: `T13.auto-pdf-linux`（`linux x86_64`, 重み `1/28`）
- **実行環境**: Linux x86_64（非 root UID=1000、`PATH=/no-node-runtime` Node 非依存、Xvfb `DISPLAY=:98`）

## 検証結果
1. `cargo fmt -p ts5250-server -- --check`: exit 0
2. `cargo test -j 2 -p ts5250-server --offline --locked`: exit 0（145 passed, 0 failed）
   - 単体試験 (`src/printer/pdf.rs`, 3 本): `%PDF-1.4` / `/Courier` / `xref` / `%%EOF` 構造・増分上限、`hard_link` 非上書き連番・取消フラグ非公開、symlink・不在・通常ファイル・読取専用 `0555` 拒否と `.part` 非残存
   - 結合試験 (`tests/auto_pdf.rs`, 3 本):
     - `auto_pdf_enforces_admin_policy_authority_and_personal_scope_isolation`: 認証モードで一般ユーザー `403 Forbidden`・管理者 `200 OK`、個人スコープのプリンターセッションが共有 `auto_pdf_directory` を継承しないことを確認
     - `auto_pdf_writes_valid_pdf_non_clobbering_and_confirms_eoj`: `Confirm` ポリシーの共有プリンターで合成 TN5250 対向から SCS ジョブ 2 件を受信し、有効な `%PDF-1.4` 自動出力・既存ファイル非上書き連番（`prt1-job-2-1.pdf`）・正 EOJ 確認（`last_decision.decision == "written"`, `judgment == "written"`）・実フルパス非露出・切断後 `.part` 残存ゼロを確認
     - `auto_pdf_fails_closed_on_readonly_symlink_missing_and_skips_host_transformed`: 読取専用 `0555`・symlink・不在ディレクトリで fail-closed（`auto_pdf.status == "failed"`, `filename` なし, 実パス非露出, `last_decision.decision == "cancel"`, `judgment == "cancelled"`, `available == false`, 部分 PDF ゼロ）および `HostTransformed` 非適用を確認
3. `DISPLAY=:98 aidev smoke`: `smoke: pass (exit 0, 19 本)`

## 未検証・対象外範囲
- Windows 環境（`T13.auto-pdf-windows`）
- OS プリンターへの自動印刷（`T13.auto-print-linux`）
- 日本語 CJK 埋め込みフォント（現行は ASCII/SBCS Type1 `/Courier` ベース）
- 実 IBM i ホストとの実機結合検証
