# 検証記録: native欄入力とREAD応答

## 現在の判定
coding T1/T2/T3の検証を完了。正式test工程/全work判定は未実施。Linuxでの基盤検証をWindows/実ホスト/新UI/全入力完成へ広げない。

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

## T2
- fmt check/workspace build/tn5250 examples build/clippy -D warnings: 全exit0（/tmp/ts5250-input-t2-{build,examples,clippy}.log）
- 最終cargo test -p ts5250-tn5250 --all-targets --offline --locked: exit0、24 binaries/228 pass/0 fail/0 ignored（14新規試験を含む。/tmp/ts5250-input-t2-final-test.log）
- source numeric470行: field48正常、Unicode return108中84正常/24明示Capacity、plain90正常、signed160中150正常/10Capacity、order64正常。436body正常目標と34bounded例外目標であり「全470byte一致」とはしない。2source entry/2JVMを別pass数へ足さない
- public GDS6/7/inline72/83の命令地点/後続WTD/latch/rollback、logical FF、effect/ReplyBytes割当前失敗の実allocation数を確認
- rootが初版wire最大長fixtureのfield範囲誤りを修正して再実行。初回lib81pass/1failは最終合格数に含めない
- 独立T2差分点検: round1/findings0
- 6変異を各対象試験がexit101/1fail（compile error無し）で検出。全sourceをbyte一致復帰し全228再試験。t2-mutation-results.json
- F38のderived exit判定はT1の狭すぎた条件を修正し、signed/right-zero/right-blank modified SFの3subtypeをproduction pathで回帰検証。原典照合はroot、内部点検と区別する

## T3
- fmt check/workspace build/tn5250 examples build/clippy -D warnings: 最終全exit0（/tmp/ts5250-input-t3-{build,examples,clippy}.log）
- 最終cargo test -p ts5250-tn5250 --all-targets --offline --locked: exit0、25 binaries/243 pass/0 fail/0 ignored（15新規試験。/tmp/ts5250-input-t3-final-test.log）
- screen288数値目標の280はSource logical完全一致、8はNLS tailの測定済み情報損失を防ぐ+13byteの意図差。ListenerとTransport→RAM OutputStreamの144packet組一致/2JVM条件はF41–43へ記録。queued240は返信/bodyとfooter状態、追加28source観測は空8/13..17および同record WCC順序。観測行や2経路をnative test pass数へ加算しない
- 全READ intentsを完全SendRecordへ置換し、public命令時点/後段失敗/secret masking/continuation prefix非再送と実allocation数の上限を検証。literalFFはlogical byteとして生成、既存wire ownerのescape契約へ渡す
- Source直接Save/Noop/Cancel/message/単独ackはqueued footerを実行せず、完成command/resumed tapeだけが送る。current-only pending AIDは0と34Directへ閉じ、全256byteを検査
- root初回clippyはcollapsible_ifで失敗。等価なlet-chainへ直し再検査。scratch初期化例外はF45へ記録し合格へ含めない
- 独立T3差分点検round1/findings0。6変異（NLS trim/queued cursor/empty footer/WCC stale unlock/saved AID/effect preflight遅延）は各exit101/1fail/compile error無し。全source byte一致復帰後、全243を再実行。t3-mutation-results.json

## 未確認 / 後続
T4–T10、正式test/review、Windows入力基盤/compiled input replay/live native比較は未完了。Session/socket/host受理/新UI/IME等はdesignの範囲外で親へ残る。
