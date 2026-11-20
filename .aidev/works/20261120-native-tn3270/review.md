# レビュー記録

## タスク点検ログ

- [must][conv:-] `crates/tn3270/src/telnet/extended.rs` 端末型のみを返すDEVICE-TYPE ISを拒否していた。 / 対応: 修正済（T2。配布ACSの固定対向2回で追認し、型を照合した上で割当名なしを許容）
- [should][conv:-] `crates/tn3270/src/telnet/engine.rs` 交渉中のトークン境界EOFを正常終了にしていた。 / 対応: 修正済（T2。基本・拡張とも未完了として分類）
- [must][conv:-] `crates/tn3270/src/screen/projection.rs` 表示可能な文字が派生Debugに出ていた。 / 対応: 修正済（T3。CellとSnapshotのDebugは本文を持たず、表示本文を入れ替えた比較で確認）
- [should][conv:-] `crates/tn3270/src/screen/projection.rs` APLの0x0fを走査開始のSIに誤認した。 / 対応: 修正済（T3。走査開始と投影でGE判定を共有）
- [should][conv:-] `crates/tn3270/src/screen/projection.rs` ホストのDUPとField Markが空白になった。 / 対応: 修正済（T3。ACSが保持する制御コードを描画用の記号へ投影）
- [should][conv:-] `crates/tn3270/src/screen/projection.rs` 既定色を決める欄保護情報が表示セルから失われた。 / 対応: 修正済（T3。ホストの色指定を保ったまま表示セルにも欄の保護状態を渡す）
