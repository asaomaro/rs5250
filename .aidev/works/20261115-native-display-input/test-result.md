# 検証記録: native欄入力とREAD応答

## 現在の判定
正式testラウンド1はAC1–AC6合格だったが、review R1のglobal消去panicで承認取消。現行はT11修正後の正式testラウンド2で全6AC合格。review R2は別工程。以下のT1–T7はcoding時の履歴であり、現行判定は末尾の正式test節を参照。pure入力基盤の合格をSession/新端末UI/host受理の完成へ広げない。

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
~~T8–T10、正式test/review、Windows入力基盤/compiled input replay/live native比較は未完了。~~ 当時の判定。T8–T10/test/Windows回帰は下の正式判定で解消。reviewは別工程で実施する。Session/socket/host受理/新UI/IME等はdesignの範囲外で親へ残る。

## 正式test（f45b4de、D53）

### 実行したもの
T10最終sourceの検証をtasks「テスト方針」に従って再利用し、ACを正式に照合した。1713dc8→f45b4deのTN5250/SCS/screen/desktop/web・Windows smoke/SCS script差分0、T10製品/公開reference9hashとLinux native33hash一致。親tasks.mdだけは独立hostserverの進捗更新によりhash変更がある。無差分の実機・通常試験を数のために反復しない。

- Linux最終42 test binary /424 passed /0 failed /0 ignored、Windows最終42 binary /423 passed /0 failed /0 ignored。両OS fmt/build/workspace clippy -D warnings/SCSとTN examples/testの6段階exit0。t10-native-checks.json。847はOS別の実行件数で847個の異なる機能を意味しない
- 同じcompiled両42本をNode無しPATHで再実行、合成Source96AID目標のlogical完全返信/status/後続READが各OSで一致。再実行やSource route数をpassへ足さない
- より新しいH0のworkspace検証はLinux474/Windows473・各49binaryで成功（20261116-native-hostserver-auth-core/integration-verification.md/json、実装8b28050）。入力/GUI sourceは同じ。追加50はhostserver試験であり本入力の新規試験へ数えない
- T10 targeted9＋cross4=13変異は全runtime検出/compile0/元byte復帰。T1–T9の変異/初回失敗/補強は各task記録とD14–D51に保持。taskcheck10件/findings6は全修正、cross1修正後R2 0。上限後のD33/D34も正式reviewへ渡す
- 最終live2独立接続のactualACS/replay/Linux/Windows比較一致。postgate上り0、機密payload/入力/返信/digestはRAMのみ。t10-live-comparison.json。native返信はホストへ送らずhost受理や実認証の合格へ変えない
- ユーザーquiet直後の元Windows GUI-only wrapperがexit0。起動5caseとSCS4case85step/各7font candidate、trusted input/document focus/Node無し成功。t10-windows-native-output.txt/json

### 受け入れ基準ごとの判定
- AC1: pass — research F1–F111/一次観測とdesign/architecture/D46–D51、native-display-input.mdの対象・Unsupported・後続表、closed InputAction/InputKeyとv2保存専用契約を照合。旧Node/JS/設定互換入口無し
- AC2: pass — T4–T9の文字/標準編集/幅/移動/完了・SBCS/DBCS/Unicode/27x132/inactive ownership/施錠/誤りhelp/Sysreqの数値目標とnative回帰。same Frame・ledger・公開masked投影を使い独立の入力値ownerを作らない
- AC3: pass — T2/T3/T7/T8の全field/screen READ・命令時点/queued footer/AID/変更欄/return capacity/mandatoryをpure回帰とSource数値で照合。T10のcompiled96AID各OSとlive RAM完全返信比較を含む。SendRecordのlogical bytesを返し、wire escapingは既存ownerへ委ねる
- AC4: pass — 共有trial/ledger、count→emit、Input/Commands/Reply/Working/Retainedの境界、Err rollback/部分domain受理/ContinuationFailed、秘密span/Debug/保存/再Sysreqの寿命をnative回帰・alloc注入・意味変異で確認。D51の8WCCgroup×modified有無も実physicalから安全に処理
- AC5: pass — t10-live-comparison.jsonの2接続/両OS比較とgate後0。host本文/入力/返信/digestを追跡しない。source replayの重複経路をnative経路数へ加算せず、未送信/host受理未確認を維持
- AC6: pass — 両OS全段階・compiled Node無し、Linux正式smokeとWindows元script全回帰成功。親T10へSession/transport/TLS/trace/PrinterSession/完全capability/未対応拡張/新UI/実IME等を残す。pure入力workの範囲で合格

### 失敗の証跡
この正式testラウンドでは失敗は発生していない。codingでのScreen-saver/error5、解除後の遮蔽/フォーカス/座標guard停止はD52/D53・t10-verification.mdに履歴として保持。最終quiet後の元script成功のみを採用した。guard緩和やskipへの置換は無し。

### 起動確認（smoke）
正式test中、専用Xvfb :193 /X11/software rendererで現行成果物のaidev smokeを実行しexit0。以下はその生出力。display_probeはverification専用exampleであり、通常製品の起動入口を増やさないためsmokeCommandsの2本を維持する。probeの起動/schema/I/O/上限は両OScompiled契約試験で検査する。

```
smoke: 20261115-native-display-input
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 2 本)
```

### 未検証の穴（skip / 環境不足）
ランナーskip/ignored0、必要Windows native回帰の保留は解消。対象外の未確認は実socket/TLS/Session/PrinterSession/trace/完全capability応答、continued/wordwrap/nonzero grid等の明示未対応拡張、新端末UI/キー割当/実IME・clipboard・実印刷/PDF・macOS実機。SCSの合成DOM/描画操作をこれらの合格へ置換しない。親T10/後続workが所有する。

## 正式review R1後の追加再現（現行: coding T11）
独立must1をrootが公開操作列で有効再現。初期CCSID37/mode誤りのsetupは正常なOnly欄を作れておらず除外した。CCSID939/Only=0へ修正し、型/Unicode/modified/inactive存在をassertした後、次の実panicを確認した。test承認は取消済み。修正/追加回帰/両OSと必要統合を再検証してから正式test R2を行う。

```
$ cargo test -p ts5250-tn5250 --lib erase_input_visits_retained_unicode_fields_without_panicking --offline --locked
   Compiling ts5250-tn5250 v0.1.0 (/workspaces/ts5250-rust/crates/tn5250)
    Finished `test` profile [unoptimized] target(s) in 1.27s
     Running unittests src/lib.rs (target/debug/build/ts5250-tn5250/cae9e2783815719c/out/ts5250_tn5250-cae9e2783815719c)

running 1 test
test datastream::input::sysreq_tests::erase_input_visits_retained_unicode_fields_without_panicking ... FAILED

failures:

---- datastream::input::sysreq_tests::erase_input_visits_retained_unicode_fields_without_panicking stdout ----

thread 'datastream::input::sysreq_tests::erase_input_visits_retained_unicode_fields_without_panicking' (1779046) panicked at crates/tn5250/src/datastream/input/edit/dbcs.rs:801:12:
index out of bounds: the len is 1920 but the index is 3433
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    datastream::input::sysreq_tests::erase_input_visits_retained_unicode_fields_without_panicking

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 201 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p ts5250-tn5250 --lib`
```

## 正式testラウンド2（8e295f3）
T11を局所commit/clean後、最終hashとACを照合。code/reference全5hashはT11検証と同一。T11のLinux477/Windows476・各49binary、全build/examples/fmt/clippy、両OScompiled Node無し各49、96SourceAID目標各OS一致、最終live2接続RAM比較/gate後0を再利用する。詳細t11-final-verification.json/t11-verification.md。953はOS別通常実行477+476であり、Node無し再実行/Source8行2JVM/4mode/2経路/step数を加算しない。ランナーskip/ignored0。

- AC1: pass — 正式R1の対象/原典/新規native API境界を維持、D54/D55/F112でglobal消去と現欄編集の所有範囲を補正。旧互換入口無し
- AC2: pass — 従前の編集/移動/完了/DBCS/Unicodeに加え、公開4modeの非zero消去、inactive保持、現欄active境界、MDT/予約slotを直接確認
- AC3: pass — 完全READ/返信のpublic数値目標/96AID各OS/実機2接続のlogical比較を修正後に再確認。logical生成をhost受理へ広げない
- AC4: pass — global全欄先行plan/予算、whole-glyph Four跨ぎ/後方破断拒否の非変更、physical MDT/NLSとcurrent buffer範囲を回帰。T11の7意味変異すべてruntime検出/compile0/bytes復帰。taskcheck R1由来のField/Eof panicもroot red→green/R2独立0
- AC5: pass — 修正後の最終成果物による2独立接続のactualACS/replay/両OS比較一致、gate後転送0、本文/返信/digestを追跡せず安全metadataだけ。t11-live-comparison.json
- AC6: pass — 両OS全検証/Node無し/必要起動回帰と手順・親後続の境界。全11task・taskcheck11件、crossは既存2round/修正済み。T11による横断変更は正式review R2でも点検する

### 失敗の証跡
正式testラウンド2では失敗は発生していない。正式review R1とtaskcheck T11 R1のred/修正は下のcoding履歴で区別する。最終runと意図的意味破損を混ぜない。

### T11 R1の現欄buffer再現（coding履歴）
```
$ cargo test -p ts5250-tn5250 --lib global_erasure_closes_four --offline --locked
   Compiling ts5250-tn5250 v0.1.0 (/workspaces/ts5250-rust/crates/tn5250)
    Finished `test` profile [unoptimized] target(s) in 1.44s
     Running unittests src/lib.rs (target/debug/build/ts5250-tn5250/cae9e2783815719c/out/ts5250_tn5250-cae9e2783815719c)

running 1 test
test datastream::input::edit::tests::global_erasure_closes_four_across_active_inactive_without_widening_caret_spans ... FAILED

failures:

---- datastream::input::edit::tests::global_erasure_closes_four_across_active_inactive_without_widening_caret_spans stdout ----

thread 'datastream::input::edit::tests::global_erasure_closes_four_across_active_inactive_without_widening_caret_spans' (1822101) panicked at crates/tn5250/src/datastream/input/edit/dbcs.rs:1131:32:
range end index 1922 out of range for slice of length 1920
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    datastream::input::edit::tests::global_erasure_closes_four_across_active_inactive_without_widening_caret_spans

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 203 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p ts5250-tn5250 --lib`
```
修正後同試験成功、4mode公開回帰と全workspaceも成功。T11実装後のlib204passと後続477/476を別機能数へ加算しない。

### 未検証の穴（現行）
必要Windows native回帰の保留は解消。対象外のSession/transport/TLS/PrinterSession/trace/完全capability・未対応拡張/新端末UI/実IME・clipboard・実印刷/PDF/macOS実機は引き続き親T10へ残す。hostへの返信実送信/受理/実認証の検証ではない。

### 起動確認（正式R2 smoke）

現行成果物を専用Xvfb :193/X11/software rendererで再実行、exit0。Windows GUIは製品/検証依存33hash不変を確認してquiet成功receiptを再利用。生出力:

```
smoke: 20261115-native-display-input
$ python3 scripts/native-smoke.py
{"scenario": "standalone", "no_node_path": true, "http_contracts": true}
{"scenario": "signal-exit", "native_gui": true, "no_node_path": true}
{"scenario": "window-close", "native_gui": true, "no_node_path": true}
{"scenario": "early-exit", "native_gui": true, "no_node_path": true}
{"scenario": "missing-assets", "native_gui": true, "no_node_path": true}
$ /usr/bin/python3 scripts/scs-html-native.py --fixture-binary target/debug/examples/scs_html_fixture
/workspaces/ts5250-rust/scripts/scs-html-native.py:234: DeprecationWarning: WebKit2.WebView.run_javascript is deprecated
  self.view.run_javascript(script, None, completed, None)
/workspaces/ts5250-rust/scripts/scs-html-native.py:227: DeprecationWarning: WebKit2.WebView.run_javascript_finish is deprecated
  response = json.loads(view.run_javascript_finish(task).get_js_value().to_string())
{"ok":true,"cases":[{"ok":true,"kind":"main","steps":28,"fontCandidates":7},{"ok":true,"kind":"raw-paint","steps":22,"fontCandidates":7},{"ok":true,"kind":"width-mismatch","steps":13,"fontCandidates":7},{"ok":true,"kind":"reading-width","steps":22,"fontCandidates":7}]}
smoke: pass (exit 0, 2 本)
```
