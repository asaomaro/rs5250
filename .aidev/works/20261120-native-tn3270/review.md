# レビュー記録

## タスク点検ログ

- [must][conv:-] `crates/tn3270/src/telnet/extended.rs` 端末型のみを返すDEVICE-TYPE ISを拒否していた。 / 対応: 修正済（T2。配布ACSの固定対向2回で追認し、型を照合した上で割当名なしを許容）
- [should][conv:-] `crates/tn3270/src/telnet/engine.rs` 交渉中のトークン境界EOFを正常終了にしていた。 / 対応: 修正済（T2。基本・拡張とも未完了として分類）
