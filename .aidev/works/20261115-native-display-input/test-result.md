# 検証記録: native欄入力とREAD応答

## 現在の判定
coding T1の検証を完了。正式test工程/全work判定は未実施。Linuxでの基盤検証をWindows/実ホスト/新UI/全入力完成へ広げない。

## T1
- Rust fmt check: exit0
- cargo build --workspace --offline --locked: exit0（/tmp/ts5250-input-t1-build.log）
- cargo build -p ts5250-tn5250 --examples --offline --locked: exit0
- cargo test -p ts5250-tn5250 --all-targets --offline --locked: 最終exit0、23 test binaries/214 pass/0 fail/0 ignored。7追加unitを含む（/tmp/ts5250-input-t1-final-test.log）
- cargo clippy -p ts5250-tn5250 --all-targets --offline --locked -- -D warnings: exit0
- 独立T1差分点検: round1/findings0
- 4つの一時変異: version1受理、保存master上書き、ackのfield_exited消去、Cancel ReplyBytes検査欠落を各1箇所に注入。対象unitが各exit101/1 test failとなり、compile errorでないことを確認した。全sourceをbyte一致で戻し、全214試験を再実行した。詳細はt1-mutation-results.json
- 初回のconst min compile失敗、malformed旧期待値の失敗、root追試追加時のprivate Debug compile失敗はD14に記録し、合格へ数えない
- F36は未接続source2JVM/別setup2経路の20行。native T1はfield_exitedをprivate状態で成立させる保持検証で、編集consumer/2つのnative入力経路を完成したとはしない

## 未確認 / 後続
T2–T10、正式test/review、Windows入力基盤/compiled input replay/live native比較は未完了。Session/socket/host受理/新UI/IME等はdesignの範囲外で親へ残る。
