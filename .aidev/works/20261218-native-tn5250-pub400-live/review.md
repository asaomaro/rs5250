# レビュー記録: 20261218-native-tn5250-pub400-live

## 独立最終レビュー（サブエージェント `99b1b45a-0ebb-4cd8-9470-1676f1ef3d10`）
- 対象差分: `main..HEAD`（`be7ce9d..1876293`）および `.aidev/works/20261218-native-tn5250-pub400-live/*`
- 判定: **CHECK: ok / FINDINGS: 2**（must: 0, should: 1, nit: 1）

### 確認項目
1. **`crates/tn5250/src/datastream/saved.rs`（`N5SF` v3 圧縮セル符号化・復号）**: OK
   - `plan()` で `total` の `SavedBytes` 上限と無確保 preflight（`read_cells_compact(..., None)`）を実施し、境界超過・整数オーバーフロー・過大確保がないことを確認。
   - `PhysicalCell` 全 10 フィールドの可逆性と `N5SF` v2 復号互換維持を確認。
2. **`display_session_probe.rs`・`tn5250-session-live.py`・`test_tn5250_session_live.py`**: OK
   - 秘密・接続先・資格情報・割当装置名・生画面本文の非漏洩、既存 3 シナリオの後方互換、タイムアウト・終了クリーンアップを確認。
3. **AC4 進捗台帳の誠実性**: OK
   - PUB400 で確認できた範囲（Linux/Windows 双方での `enhanced_live` 2/2 PASS・`N5SF` v3 `SAVE SCREEN`/`RESTORE SCREEN` 往復）と確認できないホスト制約（`printer_startup_rejected`、標準画面での `D9/51`/`D9/50`/`D9/53` 未発行）を区別し、`T10.live-host-linux` / `T10.live-host-windows` を `remaining`（`unverified`）のまま保持する方針が妥当であることを確認。

### 指摘への対応
- [should] `crates/server/examples/display_session_probe.rs`: `run_printer` で `job_outcome` 成功後に `SIGNOFF` 未確認だった場合も固定エラーを返すよう修正済み。
- [nit] `crates/tn5250/src/datastream/saved.rs`: 将来保守向けの追加境界試験メモとして記録（差し戻し不要）。
