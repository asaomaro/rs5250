# タスク結果記録: 20261218-native-tn5250-pub400-live

## T1: `enhanced_live` / `printer_live` シナリオ・ハーネス・契約試験実装
- 変更ファイル:
  - `crates/server/examples/display_session_probe.rs`（`EnhancedLive`・`PrinterLive` シナリオ、`STEP_TIMEOUT = 15s`、途中失敗時クリーンアップ、固定分類レシート）
  - `scripts/tn5250-session-live.py`（`enhanced_live`・`printer_live` 受理・因果整合検証、既存 3 シナリオの後方互換維持）
  - `scripts/tests/test_tn5250_session_live.py`（`enhanced_live`・`printer_live` 契約試験追加）
- 検証結果:
  - `cargo build -p ts5250-server --example display_session_probe --offline --locked` — PASS（警告 0）
  - `/usr/bin/env PATH=/no-node-runtime target/debug/examples/display_session_probe --self-check` — PASS (`{"version":1,"ok":true,"network":false}`)
  - `python3 -I scripts/tests/test_tn5250_session_live.py` — 6/6 PASS
