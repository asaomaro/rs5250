# Review — `20261212-native-resource-benchmark-windows`

- 独立最終レビュー担当: `research` サブエージェント (`8417614a-4a0f-40a1-b99f-915ff9cf89c8`)
- 判定: **APPROVED**（`MUST: 0 / SHOULD: 0 / NIT: 3`）
- 対象 HEAD（分岐元）: `0014c6d`

## 確認結果
1. **AC1〜AC5・native Windows 実測**: Windows 11 (`10.0.26300`, `AMD64`, 24 CPU) x86_64 MSVC 環境にて、既存 Vue.js ビルド資産（`ui/dist`, `vue-ready` / `vue-ui`）および Node なし PATH（`C:\Windows\System32;C:\Windows`）で全 7 プロセス（`ts5250-desktop.exe`×1 + `msedgewebview2.exe`×6）を Win32 `ctypes` により集計し、`idle`（3 ラウンド）・`active`（2 ラウンド）・`long-run`（2 ラウンド×5 サイクル×4 系統＝計 40 セッション）すべて終了コード 0・全合成ホスト EOF・HTTP 閉鎖・終了後残存プロセス 0 を確認。
2. **整合性・境界・安全性**: `docs/reference/native-resource-operations-windows.md`、`task-results.md`、`test-result.md` の数値・バイナリ SHA-256 が一致しており、`debug` プロファイル・合成ホスト対向・実機数時間運転未実施の境界が明記され、秘密・実機本文の混入なし。
3. **非ブロッキング指摘（NIT 3 件）**:
   - `NIT-1`: `requirements.md` / `design.md` の一部に旧記述 `WM_CLOSE` が残存（実装・D2・運用文書は `CTRL_BREAK_EVENT` で一致）。
   - `NIT-2`: `scripts/native-resource-benchmark-windows.py` 内の未使用 `post_wm_close_to_pid` / `user32` 定義（動作影響なし）。
   - `NIT-3`: `10,104–11,188 kB` の MiB 表記丸め（1024 換算では ~9.9–10.9 MiB）。
4. **台帳更新承認**: `T6.idle-windows`, `T6.active-windows`, `T6.long-run-windows` の受入済み更新を承認。
