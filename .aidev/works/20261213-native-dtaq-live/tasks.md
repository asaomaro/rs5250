# Tasks: 実機 IBM i (PUB400) DTAQ 送受信・待機・作成・削除検証

- [x] T1: `crates/hostserver/examples/hostserver_dtaq_live_probe.rs`（`Cargo.toml` 登録含む）と `scripts/hostserver-dtaq-live.py` を作成し、Linux x86_64 と Windows 11 x86_64 双方でビルド・`--self-check`・実機 PUB400 連続 2 ラウンド検証・`aidev smoke` を完了する
      対象: `crates/hostserver/Cargo.toml`, `crates/hostserver/examples/hostserver_dtaq_live_probe.rs`, `scripts/hostserver-dtaq-live.py`
      壊れ得る操作: なし（新規 example と検証スクリプト）
      確認: `hostserver_dtaq_live_probe --self-check`、Linux/Windows `hostserver-dtaq-live.py --repeat 2`、`DISPLAY=:98 aidev smoke`
      AC: AC1, AC2, AC3, AC4
