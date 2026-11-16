# task検証記録

## T1: 未使用の旧Node helper削除
- `tcp_keepalive` module/公開宣言と専用試験、Node socket文字列hint表/2関数と専用試験を削除。全crates Rust参照走査は0件（rg exit1）。alias/converter追加無し
- root実行: cargo fmt --all -- --check、cargo test -p ts5250-base --all-targets --offline --locked（10 passed/0 failed/0 ignored）、同package clippy -D warnings、cargo check --workspace --offline --lockedは全てexit0
- 端末device宣言/フォント/その他error語彙の試験は保持。削除のため代替テストや削除規則を写すテストは追加しない。Windows全workspace再検証はT7/正式testで実施
- taskcheck R1/R2は各0。root追加探索1で現行公開手順も同期し、全5filesをR2で確認済み。strictと差分を確認してtask commitする

## T2: pure portmapper
- 閉じたTarget(SignOn/6general Service)とSecurityからstatic ASCII requestを返す。exact5byte/+BE signed32を検査し1..65535だけNonZeroU16へ。原典はrootが再直読、創作的コード/コメントは持ち込まない
- 数値fixtureはtests/data/port_mapper.jsonへ単一所有で移動、来歴とSHAはport-mapper-provenance.json。Source要求32行中Native28/DDM4対象外、返信52行は正常6/Native port拒否8/lead拒否28/cut10。これを4つのRust試験で確認し、row/route/JVM数をtest数に足さない
- 初回fmt checkだけ差分でexit1、root fmtで整形。限定4試験、必要examples build、hostserver all-targets 54 passed/0 failed/0 ignored（8 binaries）、all-targets clippy -D warnings成功
- root逐次変異8件は全てcompile成功後runtime失敗し検出。source bytes/SHA復元。復元後no-default-features mapper4試験とfmt check成功。t2-mutation-results.json参照。秘密/実機値無し。追加探索0（累計1）
- taskcheck R1は指摘0。strict/差分確認後にtask commitする
