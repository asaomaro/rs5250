# Review — `20261212-native-distribution-windows`

- 独立最終レビュー担当: `research` サブエージェント (`afd2a5cd-918a-4a26-99fd-784beb14400c`)
- 判定: **APPROVED**（`MUST: 0 / SHOULD: 0 / NIT: 2`）
- 対象 HEAD（分岐元）: `e8fdd09`

## 確認結果
1. **AC1〜AC5・native Windows 証跡**: `docs/reference/windows-distribution.md`、`scripts/package-windows.py`、`scripts/windows-distribution-smoke.py`、および `task-results.md` / `test-result.md` により、native Windows x86_64 MSVC ビルド（`ts5250-server.exe` SHA-256 `9bebf2b2d7aba7e11694dbc44a7873c38554e13abe5ed19381b77df43f72b4bd`、`ts5250-desktop.exe` SHA-256 `a396c46e3c528afdbd029d27555fd85df839f2519b91b582c1e61119c5f2da90`）、Node なし PATH クリーン導入・TN5250 Enter (`0xF1`) 往復・明示切断・WebView2 デスクトップ起動・削除（`--state-dir` 保全）、3 経路失敗時保全（改ざん / ACL 拒否 / ロック済み実行ファイルによる切替え途中ロールバック）・失敗後 `v0.1.0` 再起動・`v0.1.1` 更新後データ保持がすべて確認されている。
2. **安全性・Node.js 非依存・境界**: `install.ps1` / `uninstall.ps1` は許可リスト・パス安全性・SHA-256 事前事後検証を備え、`--state-dir` に触れない。Node.js 実行依存なし、秘密・実機本文の混入なし、実機・IME・コード署名・macOS との境界も明確。
3. **非ブロッキング指摘（NIT 2 件）**:
   - `NIT-1`: `install.ps1` / `uninstall.ps1` の `$rel` 検証で NTFS ADS 対策として `:` も拒否すると多層防御になる（既存の許可リストと SHA-256 検証で緩和済み）。
   - `NIT-2`: `scripts/windows-distribution-smoke.py` の `errors="replace"` のインデント微調整（動作影響なし）。
4. **台帳更新承認**: `T14.install-windows` および `T14.update-windows` の受入済み更新を承認。
