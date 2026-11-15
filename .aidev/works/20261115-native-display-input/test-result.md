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


## T6
- 最終cargo test -p ts5250-tn5250 --all-targets --offline --locked: exit0、25 binaries/293 pass/0 fail/0 ignored（新規25試験・既存1件更新、/tmp/ts5250-input-t6-final-test.log）。fmt check/workspace build/tn5250・scs examples build/clippy -D warningsは最終全exit0（/tmp/ts5250-input-t6-{final-build,examples,scs-examples,final-clippy}.log）
- Only/Pure/Either/Openのstaged編集・局所SOSI・挿入/削除/Backspace/消去とMDTを接続。NoModeの実inline shiftを含み、literal fallback byteだけを構造化しない。公開入力/通知/移動/auto-enterはT7–T9のseamのまま
- 新数値fixtureは9ファイル/9656行をcrateへ単独所有、work metadataの全rows/hashをroot照合（t6-numeric-map.json）。この観測件数や2経路はnative試験関数数へ加算しない。NativeのSource対照は176行、別にD28拒否16行/F75 PS情報保持差4行。Source例外244行を成功目標にしない
- F61–75の原典をrootが直読。通常OnlyのFA依存・insert/overwrite別cursor、NoSOIの予約slot、Unicode Pure growth、InlineSOSI、5実CCSID configを検証。Source WDSFで独立A/Bを作る初期probeとその失敗baselineは不成立として除外し、F75はPS primitive setupだけの証拠とする
- 初回Onlyの過剰SOSI条件、Pure正常growth後の全pair条件、NoSOI all-Null限定をSource数値と追加回帰で修正。F71のroot red、R1の2red、D33の短欄Err(InvalidFrame) redは実compile後の失敗を確認し、setup作成時のcompile/testエラーは最終passへ含めない
- 独立T6点検R1 must2（Four low側残留・Delete destination旧roleによるglyph破断）/R2 findings0。どちらもwhole-glyph/role移動回帰で修正。D33の短欄fit18とD34の追加回帰はR2後であり、上限2回のため60 reviewへ明示的に引き継ぐ
- 最終15変異（型gate/早期Either flag/Pure delta/Four suffix/挿入予約/closing SI/DBrole移動/NLS/Nulltail pair/末尾予約/NoMode経路/fallback誤構造化/Working累積/短欄domain/SOSI vacancy）は全exit101・実失敗1〜3件・compile error0。baseline25pass必須、全source byte一致復帰を照合。t6-mutation-results.json。初期survivorと無効baseline batchは別artifactで残し、最終成功数に混ぜない
- 残るdead_code expectは既存5件のみ（Outcome/character/delete/Erase/erase、T8接続時撤去）。新規expect/allowやNode/ACS/Javaを通常Cargoへ持ち込まない。author追加探索0/root4でwork累計7

## T7
- 最終25 binaries /316pass /0fail /0ignored /警告0（23新規試験、/tmp/ts5250-input-t7-final-test.log）。fmt/diff check、workspace build、tn5250・scs examples build、workspace全target clippy -D warningsは全exit0（/tmp/ts5250-input-t7-final-{build,examples,scs-examples,clippy}.log）
- 欄移動/完了/mandatory/符号/右寄せ/checksum/Dup/FMとauto-enter意図をprivate同ownerへ統合。共有readonly reference/checksumの規則は一つのbudget coreを使う。公開input/AID send/lock/error-helpはT8、SysreqはT9、両OS/liveはT10へ残す
- 数値観測17ファイル784行をcrateへ単独所有し、rootがpath/rows/hashを照合。直接590行、pre-AID手順4行、glyph保全8行、Source範囲外4行を分ける（t7-numeric-map.json）。観測・経路・step数を316passへ加算しない
- F76–F94の一次照合と2JVM測定はroot。Rejectedでも先行受理文字/EOFを保持するD35、hintのsave/CU/CF/方向D36/D39、Unicode奇数fill/role保全D37/D38、AID段階分離D40、動的Dup owner D41を反映。Source opaque snapshotはRAMだけ、Node/ACS/Javaを通常Cargoや製品へ入れない
- R1 must1（right-adjust左端Four分断）を有効Nulltail fixtureと移動前閉包検査で修正。R2 findings0。setup不足の初期redは除外、t7-r1-mutation.jsonに有効baseline→runtime failure/compile0/byte復帰を記録
- 一時変異16件は全runtime failure/compile0/byte一致復帰。初回CU clear survivorは専用CF/IC保持・両CU clear試験を追加して検出。初回履歴t7-mutation-first-run.json、最終t7-mutation-results.json。matcher不一致の停止は未変更で、検出件数へ加えない
- 一次点検でHome/BackTab/End、stale hint、Character insert-AID cursor/ready、explicit fill20cursor、Open macro書込位置/Unicode Dupの幅を補正。初回/中間の失敗と境界はt7-verification.md、後続consumerへの注意はt7-handoff.md
- exact dead_code expectsは既存5＋T8 consumerを待つKey/character/keyの3件、広いallow無し。追加探索root9/author2、T7計11・work累計18（t7-lookups.md）

## 未確認 / 後続
T8–T10、正式test/review、Windows入力基盤/compiled input replay/live native比較は未完了。Session/socket/host受理/新UI/IME等はdesignの範囲外で親へ残る。
