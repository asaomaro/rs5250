# 検証記録: native欄入力とREAD応答

## 現在の判定
coding T1–T5の検証を完了。正式test工程/全work判定は未実施。Linuxでの基盤検証をWindows/実ホスト/新UI/全入力完成へ広げない。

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

## T4
- fmt check/workspace build/tn5250 examples build/clippy -D warnings: 全exit0（/tmp/ts5250-input-t4-{build,examples,clippy}.log）
- 最終cargo test -p ts5250-tn5250 --all-targets --offline --locked: exit0、25 binaries/256 pass/0 fail/0 ignored（13新規試験。/tmp/ts5250-input-t4-final-test.log）
- 全10組×65536unitの幅、全65536unitの1unit uppercase/1190変化、narrowとwide各5×65536unit、補助5×1048576scalarの数値目標を通常Cargoで照合。Source例外sentinelはEncoding目標。追加のcase240行からUnicode120目標を同じfixtureで抽出。観測件数とnative試験関数数を混ぜない
- RootはF46–49原典を開き、2JVM一致とF50の実Unicode field328行を別consumerとして照合。初版scratch/検査の例外・全正常assertion失敗はresearchに記録し成功へ含めない
- Spanはprojectionと共有し、入力Scalar Two/受信WireUnit Four、行跨ぎ/末尾/破断pair、span両端とphysical allowed範囲/非破壊planを検証。Fieldの動的input_len/実編集は今回変更していない
- 独立T4点検round1/2ともfindings0。8変異（legacy幅/uppercase identity/wide monocase/input fallback/補助scalar/Four span/codec Working/Either space）を各exit101/1fail/compile error無しで検出。全sourceをbyte一致復帰して全256再試験。t4-mutation-results.json
- Runtime16数値binは計847424byte（t4-numeric-map.json）。これはファイル長でありRSSの主張ではない。数値fixture/Source metadataの単一所有と元digestをrootが照合
- temporary expectは未使用private character型/classify/encodeとglyph_span/EditPlanだけに限定しT5で実consumer追加時に撤去。test/fmt/build/clippyにwarning無し。公開input成功stubは無し

## T5
- fmt check/workspace build/tn5250 examples build/clippy -D warnings: 全exit0（/tmp/ts5250-input-t5-{build,examples,clippy}.log）
- 最終cargo test -p ts5250-tn5250 --all-targets --offline --locked: exit0、25 binaries/268 pass/0 fail/0 ignored（12新規試験。/tmp/ts5250-input-t5-final-test.log）
- 2216新edit数値行＋既存case240＋NLS42＝2498行を通常Cargoで照合。gate/value/runtimeと明示D7/D25/D26差を検査し、T7完成移動/T8help通知は数えない。F54のedge30観測は別のroot証拠でありこの2498へ加算しない
- Unicode全glyph Two/Four置換・shift・READ、意味prefix/補助2unit/NUL/FFFF、sign保全、NLS位置、MDT/exit/start0、秘匿とWorking/Work・宣言外の失敗原子性を直接検証。汎用codecのゼロ置換best-fitもround-tripで拒否しcanonical側を許す
- 初回111pass/3failと続くtargeted8pass/2failから、NLS12cellを全1920と比較した誤り、declared_len固定8、lossy列挙/入力位置、Encodingとfitの優先順位、codec best-fit誤認をD28のとおり修正。失敗runは最終passへ含めない
- 独立T5点検round1 must1（重複欄の値復活）/round2 must1（左端Fourの片割れ消去）を各修正。両public receive回帰は修正前exit101/1fail・compile error無しを確認し、修正後を再試験。上限2round後の追加taskcheckは行わず正式reviewへ渡す。t5-review-regressions.json/D29
- 10一時変異：Scalar unit数/ScalarFFFF/following値容量/NLS/modified選択/sign保全/SBCSとDBCSのround-trip/左端/physicalMDT。各exit101/1fail/compile error無し、全source byte一致復帰後に全268再試験。t5-mutation-results.json
- 7つのwork観測full tableはcrate fixtureへ一本化し、rootが全rowsと元file SHAを照合してmetadataへ射影。通常Cargoへ.aidev/ACS/Java/Node依存を持ち込まない。既存case fixtureを再利用して期待値を二重所有しない
- T1 field_exited/T4準備expectsを撤去。残るprivate Outcome/character/delete/Erase/eraseの5exact expectsはT8 dispatcher接続時に撤去する具体理由付き。DBCSモード編集はT6まで明示Unsupported、公開input stub無し
- 作者unplanned lookup0、root追加1でwork累計3。正式Windows/live/全入力統合はT10と正式test/reviewへ残る

## 未確認 / 後続
T6–T10、正式test/review、Windows入力基盤/compiled input replay/live native比較は未完了。Session/socket/host受理/新UI/IME等はdesignの範囲外で親へ残る。
