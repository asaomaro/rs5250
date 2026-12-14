# Task Results: 20261214-native-ddm-live

## T1 完了記録
- 対象 HEAD 基盤: `2172108`（branch `feature/native-ddm-live`）
- 実機 PUB400 で発見・修正した不具合:
  - `crates/hostserver/src/client/ddm/member.rs`: IBM i `QRWTSRVR` の `S38OPEN` 応答が同一 `Object` フレーム内に `S38OPNFB (0xd404)` と後続 `S38IOFB (0xd402)` の 2 オブジェクトを返す実機仕様に対応（`0xd402` 以外の後続オブジェクトや 3 個目以降は引き続き `UnexpectedReply` で拒否）。
  - `crates/hostserver/src/client/ddm/tests/member.rs`: 回帰単体テスト `open_feedback_accepts_trailing_s38iofb_and_rejects_unknown_trailing_object` を追加。
- 追加資産:
  - `crates/hostserver/Cargo.toml`: `[[example]] name = "hostserver_ddm_live_probe"` (`required-features = ["client"]`)
  - `crates/hostserver/examples/hostserver_ddm_live_probe.rs`: 認証ユーザー自身のライブラリー（`<USER>1` または `<USER>`）上に `RUNSQL CREATE TABLE <LIB>/TS5250DM (TAG CHAR(20) CCSID 37)` で一時 PF を作成し、DDM 認証→メンバー open→`write_one`→`write_many`→メンバー close→DDM close→`DLTF` 削除→不在確認→Command close の 12 工程を完結する probe。
  - `scripts/hostserver-ddm-live.py`: `common.decode_document` とステップ別閉じた `STEP_FAILURES` を持つ stdlib 単独ランナー。
- 検証結果:
  - 厳格デコード負対照: 5/5 拒否確認 (`DDM_DECODE_OK 5`)
  - `cargo test -p ts5250-hostserver --features client client::ddm --offline --locked`: 全件合格
  - Linux x86_64: ビルド（警告 0）、Node 非依存 `--self-check` exit 0、実機 PUB400 2/2 連続合格（全 12 工程、`exit_code: 0`）
  - Windows 11 x86_64: ビルド、Node 非依存 `--self-check` exit 0、実機 PUB400 2/2 連続合格（全 12 工程、`exit_code: 0`）
  - `DISPLAY=:98 aidev smoke`: pass (19/19)
- 受入経路影響: `T11.ddm-live-linux`, `T11.ddm-live-windows`（独立最終レビュー通過後に `accepted` へ更新）
