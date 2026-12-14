# Task Results: 20261214-native-spool-live

## T1 完了記録
- 対象 HEAD 基盤: `b0187fe`（branch `feature/native-spool-live`）
- 追加資産:
  - `crates/hostserver/Cargo.toml`: `[[example]] name = "hostserver_spool_live_probe"` (`required-features = ["client"]`)
  - `crates/hostserver/examples/hostserver_spool_live_probe.rs`: 本人ジョブで `OVRPRTF FILE(QPRTLIBL) USRDTA('RS5250SP') OVRSCOPE(*JOB)` + `DSPLIBL OUTPUT(*PRINT)` により検証専用 SCS スプールを新規生成し、一覧特定→属性確認→待ちメッセージ確認→本文読取(`Eof`)→ハンドル閉鎖→SCS 復号→削除→削除後不在確認(`HostRefused`)→PrintClient 閉鎖の全 13 工程を完結する probe。
  - `scripts/hostserver-spool-live.py`: `common.decode_document` とステップ別閉じた `STEP_FAILURES` を持つ stdlib 単独ランナー。
- 検証結果:
  - 厳格デコード負対照: 5/5 拒否確認 (`SPOOL_DECODE_OK 5`)
  - Linux x86_64: ビルド（警告 0）、Node 非依存 `--self-check` exit 0、実機 PUB400 2/2 連続合格（全 13 工程、`exit_code: 0`）
  - Windows 11 x86_64: ビルド、Node 非依存 `--self-check` exit 0、実機 PUB400 2/2 連続合格（全 13 工程、`exit_code: 0`）
  - `DISPLAY=:98 aidev smoke`: pass (19/19)
- 受入経路影響: `T11.spool-live-linux`, `T11.spool-live-windows`（独立最終レビュー通過後に `accepted` へ更新。`T11` 全経路完了）
