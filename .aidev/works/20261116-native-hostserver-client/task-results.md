# task検証記録

## T1: 未使用の旧Node helper削除
- `tcp_keepalive` module/公開宣言と専用試験、Node socket文字列hint表/2関数と専用試験を削除。全crates Rust参照走査は0件（rg exit1）。alias/converter追加無し
- root実行: cargo fmt --all -- --check、cargo test -p ts5250-base --all-targets --offline --locked（10 passed/0 failed/0 ignored）、同package clippy -D warnings、cargo check --workspace --offline --lockedは全てexit0
- 端末device宣言/フォント/その他error語彙の試験は保持。削除のため代替テストや削除規則を写すテストは追加しない。Windows全workspace再検証はT7/正式testで実施
- taskcheck R1/R2は各0。root追加探索1で現行公開手順も同期し、全5filesをR2で確認済み。strictと差分を確認してtask commitする
