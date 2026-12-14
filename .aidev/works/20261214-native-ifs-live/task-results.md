# Task Results: 20261214-native-ifs-live

## T1 完了記録
- 対象 HEAD 基盤: `2c73e77`（branch `feature/native-ifs-live`）
- 追加資産:
  - `crates/hostserver/Cargo.toml`: `[[example]] name = "hostserver_ifs_live_probe"` (`required-features = ["client"]`)
  - `crates/hostserver/examples/hostserver_ifs_live_probe.rs`: `/home/<profile>/ts5250_ifs_live` のみを使用する 12 工程ライフサイクル probe（`file_open` → `home_stat` → `mkdir` → `write_file` → `list_dir` → `read_file` → `update_file` → `rename_file` → `read_renamed` → `delete_file` → `rmdir` → `file_closed`）。
  - `scripts/hostserver-ifs-live.py`: `common.decode_document` とステップ別閉じた失敗分類 `STEP_FAILURES` を持つ stdlib 単独ランナー。
- 検証結果:
  - 厳格デコード負対照: 5/5 拒否確認 (`IFS_DECODE_OK 5`)
  - Linux x86_64: ビルド（警告 0）、Node 非依存 `--self-check` exit 0、実機 PUB400 2/2 連続合格（全 12 工程、`exit_code: 0`）
  - Windows 11 x86_64: ビルド、Node 非依存 `--self-check` exit 0、実機 PUB400 2/2 連続合格（全 12 工程、`exit_code: 0`）
  - `DISPLAY=:98 aidev smoke`: pass (19/19)
- 受入経路影響: `T11.ifs-live-linux`, `T11.ifs-live-windows`（独立最終レビュー通過後に `accepted` へ更新）
