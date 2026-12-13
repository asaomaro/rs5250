# Task Results: 20261213-native-ime-linux

## T1 (`scripts/ime-linux-smoke.py` + `ui/src/components/ScreenGrid.vue` + `ui/dist/`)
- **実装・修正内容**:
  - `scripts/ime-linux-smoke.py` を新規作成。`Xvfb :98` 上の独立 `dbus-run-session` + `fcitx5` (`mozc`) から未改造 `target/debug/ts5250-desktop --web-root ui/dist`（`PATH=/no-node-runtime`）へ X11/Xtst 実打鍵し、合成 CCSID 939 TN5250 ホストへの電文到達を連続 2 ラウンド検証。
  - 実 OS IME 検証で露呈した既存 Vue `ui/src/components/ScreenGrid.vue` の 4 件の WebKitGTK 4.1 (`wry`) + `fcitx5-mozc` 欠陥を最小修正し、`bun build.ts`（`vue-tsc` 型検査含む）で `ui/dist/` を再ビルド（D2）。
- **検証結果**:
  - `(cd ui && /tmp/rs5250-vue-research/bun-linux-x64/bun build.ts)`: exit 0（`vue-tsc` エラー 0、`dist/` 生成完了）
  - `DISPLAY=:98 python3 scripts/ime-linux-smoke.py --rounds 2`: exit 0
    - `{"ok": true, "node_free_path": true, "original_vue": true, "os_ime": "fcitx5-mozc", "rounds": 2, "results": [{"round": 1, "active_im": "mozc", "wrapping_dbcs_commit": true, "cancel_escape_no_misfire": true, "overwrite_insert_select_replace": true, "enter_no_misfire_during_ime": true, "ccsid939_wire_exact": true, "exit_code": 0}, {"round": 2, ...}]}`
  - `DISPLAY=:98 aidev smoke`: exit 0（19/19 pass）
- **進捗経路への影響**: `T5.ime-linux`（重み 1/15）を最終レビュー通過後に `accepted` へ更新予定（`89.2% → 89.7%`）。
