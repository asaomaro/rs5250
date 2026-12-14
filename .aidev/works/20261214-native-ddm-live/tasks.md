# Tasks: 実機 IBM i (PUB400) DDM メンバー開閉・レコード書込み検証

- [x] T1: `crates/hostserver/examples/hostserver_ddm_live_probe.rs`（`Cargo.toml` 登録含む）と `scripts/hostserver-ddm-live.py` を作成し、厳格デコード負対照・Linux x86_64 / Windows 11 x86_64 双方でのビルド・`--self-check`・PUB400 実機連続 2 ラウンド検証・`aidev smoke` を完了する
      対象: `crates/hostserver/Cargo.toml`, `crates/hostserver/examples/hostserver_ddm_live_probe.rs`, `scripts/hostserver-ddm-live.py`
      壊れ得る操作: なし（新規 example と検証スクリプト）
      確認: 厳格デコード負対照、`hostserver_ddm_live_probe --self-check`、Linux/Windows `hostserver-ddm-live.py --repeat 2`、`DISPLAY=:98 aidev smoke`
      AC: AC1, AC2, AC3, AC4
