# 決定記録

## D1: T1は共有数値の所有移動とallocation-free kernelに限定する

- 根拠: 親architecture C1/T1 scope。rootがactual ACS AS400PackedDecimal/AS400ZonedDecimalのconstructor/toBytes/toObject、SQLDecimalのraw変換をscratchで直読した。precision1..63、scale<=precision、packed幅、正F/負Dのemit、A/C/E/F正とB/D負のdecode、zonedの非末尾zone不検査を確認した。表現/コメント/vendor成果物は取り込まない
- 決定: Decimal/厳密packed-zonedをnumericへ移し、全利用側を直参照にする。ProgramErrorへ6分類を明示mapする。Program予算/値/文字は元ownerへ残し、非zero packed余白nibbleの既存Program拒否も維持する。SQL独自のscale/NULL/日時は後続task
- 保証限界: libraryのforbid unsafeを維持。新integration allocation observerだけは既存integration試験同様にSystemへ直接委譲するtest専用unsafeを使い、production allocator hookを加えない。検査中の型/codecはallocation-freeでも、Decimalの所有parse/newそのものは所有allocationを持つ
- 影響: Program実体が変わるためprogram親の過去source snapshotを現在snapshotの正式統合合格へ再利用しない。現T1の通常回帰と、後続親の全workspace/安全live/GUIを区別する

## D2: T1検証を固定してローカルコミットし、T2へ進む

- 証拠: verification/t1-{linux,windows,mutations}.jsonとt1-checks.md。各OS pure310/client457/同47成果物Node無し457、doc1、必要examples/clippy/fmt、独立taskcheck0件。変異3件のruntime失敗/完全復元/関連試験再成功
- 決定: 子T1だけ完了へ更新する。初回MSVC launcherのquote失敗は製品build失敗と混ぜず保管。Programの過去source snapshotの留保を親D18/確認表へ同期した
- 影響: strict/明示stage/秘密scan/Conventional Commit/clean成功後、T2のpure SQL予算/errorへ進む。SQL実機や子全体test/reviewの完了は主張しない

## D3: T2の未指定absoluteを拡張せず、entry自体も有界課金する

- 背景: 親architecture C2のabsolute表にはframes/logicalCP/metadata fields/diagnosticの引上げ値が無い。retained entry数の独立上限も記載されていない
- 決定: それらはdesignの既定64/1024/1024/64をabsoluteにも使い、根拠の無い拡張をしない。各retained entryに非zero固定costをbytesへ課金し、payload capacityと別計算する。zero-size entryも無制限に作れない通常試験を置く
- 理由/限界: 上限政策は新規nativeの選択で原典値ではない。実allocationのcapacity/要素領域と固定costの課金モデルを説明し、allocator/Arc/OS内部全物理メモリの完全計測を保証しない。ProgramBudgetのscopeをSQLへ無断流用しない
- 影響: T2内のpublic limits/ledger契約としてレビューし、後続value/row/LOB ownerは同ledgerへleaseを持つ

## D4: T2の実行予算を台帳へ独立所有できる形に修正する

- 背景: 初稿のWorkBudget→ExecutionWork→OperationWorkは&mut借用を入れ子にした。初期lib/limits試験は成功したが、rootと独立taskcheck R1がDatabaseのsession budgetとRegistry内ExecutionWorkを同居できないことを確認。report T2 --findings 1を修正前に記録した
- 決定: execution counterは独立ownerとし、operation中だけsession/実行counterへ排他的に結合する。private context identityで別sessionへの誤結合を拒否し、複数executionを同時保持して交互fetchしても累積を失わない形にする。unsafe自己参照/常駐actor/グローバル登録は使わない
- 影響: 既存の3段atomic/単調/drop後返金無しの試験に、実際のDatabase形のowned struct/複数execution/誤owner拒否を追加する。ルールの書換えとしてT2全体をR2で再点検し、初稿の成功はverification/t2-initial.jsonへ別保存する

## D5: 修正後T2の限定検証を確定し、T3へ進む

- 証拠: t2-{linux,windows,mutations}.json/t2-checks.md。両OS対象20件/同2binary Node無し20件、doc4、client all-targets lint/type、fmtが成功。R1 must1→所有ルール修正→R2指摘0をCLIで記録した
- 訂正: commentaryで集計前に12件と説明したが、実logはlib11＋target9＝20であり次commentaryで訂正。初稿19件は別receiptのまま。計測を推測で補完しない
- 決定: 子T2だけ完了とし、strict/明示stage/秘密scan/local commit/clean後にT3のexact SQL数値/descriptorへ進む。全package/workspace/SQL liveは本taskの範囲外として親に残す
- 手順: R1 start後にrootがformatだけを当て、委譲前からソース固定で点検を受けた。R2はfmt完了後にstartし全差分を再点検。最後のfmt checkのsession終了確認がWindows起動より後になったため、以後は返却runningを完了と扱わず確認してから次Cargoを始める。source変異/編集とCargoは重ねていない

## D6: T3のbinary数値precisionを表示桁数で拒否する案を破棄する

- 背景/証拠: T3 authorの未実装案はinteger precision5/10/19、float precision0固定だった。rootが原典factory/raw変換を再直読し、定数CAST7列のprepare-onlyをSource2freshで測定した（親research F39/verification/source-numeric-metadata.json）
- 決定: binary整数/floatはwire precisionをopaque metadataとして保持し、decimal桁数制約へ使わない。widthはinteger2/4/8とfloat4/8を厳密検査、integer scaleも別に保持して除算/丸め/切捨てしない。Decimalだけはprecision/scaleとwire幅を検査する
- 破棄: ~~integer precision5/10/19・float precision0を通常metadataの受理必須値にする~~。実機4/9/19・24/53と原典の未使用事実が反証した。コードへ入れる前に止め、未測定値へ断定を広げない
- 影響: 実7shapeと整数最大値の合成oracleを通常試験へ足す。Source prepare/cleanup成功をnative execute/fetchへ読み替えず、receipt scopeを限定して保存する

## D7: T3の最初の値consumerへimmutable予算参照を渡す

- 背景: 新SqlValueは同じOperationWorkのlimitsを参照し、同じRetentionLeaseの実課金を後続admissionへ提示する必要があった
- 決定: limits.rsへimmutable `OperationWork::limits`とcrate-private `RetentionLease::charged_bytes`の2accessorだけを追加した。policyを複製せず、release/所有抽出/Cloneは追加しない
- 影響: T3の対象アンカーにlimits.rsを追加して独立taskcheckへ含めた。想定外のproducer API探索としてcodingのunplanned_lookupsを1件計上する。元のpolicy/課金規則は不変。整数/float metadataの判断はD6/F39へ辿る

## D8: root一次照合でu16 metadata案を破棄し、signed16を保持する

- 背景: T3 R1内部点検0、初稿両OS試験/変異等は成功したが、rootがformat getter本体を追加直読しprecision/scaleがsigned16、CCSIDだけunsigned16と確認した（親research F40）。最初のrootのu16指示は誤りだった
- 決定: ~~precision/scaleをu16 opaque metadataとして保持する~~。i16へ変更して負metadataも符号を維持し、Decimalのみchecked非負/桁63制約を使う。整数/float raw codecではmetadataから勝手に算術や表示を推定しない
- 証拠: Source actual3format/raw getter・負scale SQLIntegerをsynthetic2freshで確認。初回coarse失敗、getterのみ弱いfixture、header count/record/field幅検査を足した最終fixtureを区別し、実ホストの負metadata到来を主張しない。旧成功行列はt3-pre-signed-correction.jsonへ分離した
- 影響: T3のvalue/ValueRef/constructor/descriptorとnegative/MIN/MAX fixtureを訂正し、型ルール書換えとしてR2全差分点検/両OS/変異/Node無しを再実施する。root一次指摘はdelegated findingsへ後付けで混ぜない。F39の実7positive shapeは不変

## D9: signed化後のT3を検証し、T4へ渡す

- 証拠: verification/t3-{linux,windows,mutations}.jsonとt3-checks.md。両OS対象21/同2成果物Node無し21、doc6、client全target lint/type、fmtが成功。signed化後のruntime変異6件/完全復元/関連試験再成功、TaskR2全差分0件
- 決定: 子T3だけ完了。D6/D8の原典訂正とSource2fresh scope、初稿成功/Source弱いfixture/失敗の別記録を保持する。strict/明示stage/秘密scan/local commit/clean成功後にT4へ進む
- 影響: public値はunscaled+signed scale/floatbits/Decimalを保持し旧Node型/aliasを持たない。後続text/Boolean/inline LOBと日時/NULL、wire/consumerは未実装。全体のSQL完了を主張しない

## D10: T4は型ごとのprefix単位とpaddingを明示し、Sourceの情報欠落を再現しない

- 根拠: 親F41/source-text-binary-inline.json。root原典直読とfixed4/variable3/binary-inline5＋Boolean全256のSource pure2fresh。SBCS/mixed/純DBCS/UTF16/UTF8、prefixbyte/unitとfield外tail不変を別条件で確認した
- 決定: VARCHAR系byteprefix2、GRAPHIC系2byte-unit prefix2、BLOB/CLOB byteprefix4、DBCLOB2byte-unit prefix4を型/formで持ち、CCSIDだけで推測しない。固定文字padはデコードで保持。新emitはfield内unused tail0/field外保持、範囲超過/変換不能/不正prefixをpreflight拒否し、切捨てない
- 限定例外: Source Booleanの254入力のraw→F1情報欠落を実測したため、nativeはF0/F1以外をInvalidValueとしてrawをcaller ownerに残す。Booleanの全byteをACSと同じtrueへ潰さない。実ホストの不正値到来は未確認
- 対応境界: graphic/DBCLOBはStrictCodecが持つ純DBCS300/16684とUTF16BE1200/13488の2byte系を明示対象とする。mixed/SBCS graphic組合せ、Text65535は未対応を返し、後続wire mapperが既知bit-data/Blob型をbinary APIへ割り当てる。Sourceが絶対に送らないという主張ではなく、本workの未確認/未対応境界
- 影響: T3のsigned metadata/数値契約を維持し、StrictCodec所有元を再利用する。文字/byteの新ownerもcapacity/全pass work/原子性を課金し、stream/remote LOC/日時/NULLを先取りしない

## D11: T4の両OS検証を確定し、日時へ進む

- 証拠: verification/t4-{linux,windows,mutations}.jsonとt4-checks.md。両OS対象30/同3成果物Node無し30、doc6、client全target lint/type、fmt、runtime変異6件と完全復元後30再成功。独立T4 R1は0件
- 決定: 子T4だけを完了し、strict/明示stage/秘密scan/local commit/clean成功後にT5へ進む。Source pure2freshのscopeと未確認graphic/CCSID境界を保持する
- 影響: text/binary/Boolean/inline LOBのpure ownerとwire field変換が利用可能。日時/NULL/cell/remote LOC/SQL consumerは残り、全体完了を主張しない

## D12: T5はISO componentとfraction桁を保持し、wire形式を明示する

- 根拠: 親F42/Source pure2freshと既存F34の実機境界。rootがactual日時raw変換、timestamp buildString/getScale、hour24補正を直読した
- 決定: secret native Date/Time/Timestamp ownerを持ち、timezone/calendarへ変換しない。DATE幅10、TIME幅8、TIMESTAMP fraction0桁は19、1..12桁は20＋桁数。descriptorの変換CCSIDを明示し、ISO digits/punctuationが各1byteとなるstrict codecに限定する
- 理由/代替: Sourceのwidth20→scale0補完、low nibbleだけのdigit解釈、日付正規化を持ち込まない。fractionは末尾0も含む元桁数を保持し、round/truncateしない。hour24のfraction組合せ等はrootが実機確認中であり、推測した拒否条件を先に確定しない
- 影響: T4のlayoutを一般日時parserへ広げず、必要なtemporal owner/field変換をT5内で追加する。原典/実測の境界結果は後続決定へ追記する

## D13: 実機でhour24の範囲を確定し、MappingErrorの独立性を維持する

- 証拠: 親F43の実機Source2fresh。TIME24/TS24＋全fraction0はindicator0でraw hour24。不正second/fraction、1500無効leap日、year0はindicator-2。queryとrowだけの成功では区別できなかった
- 決定: Time24はminute/second0、Timestamp24はさらに全fraction0を必須にし、24を0へ正規化しない。Gregorian日付/年範囲を検査する。T6/02のSqlCellは-2をNULLへ潰さない
- 破棄: ~~初稿helperのaccepted rowを正常日時受理と解釈する~~。lazy翻訳前component＋indicator欠落の弱いfixtureだった。初稿を別receiptに残し、訂正後のindicator/明示materializationだけを判断へ使う。Source pureが不正組合せを往復できた事実をホスト受理へ広げない
- 影響: T5authorへ初稿のzero-fraction指示を一旦撤回し、実機再確認後に同条件を根拠付きで確定した。warningの数/値は未測定。nativeの実SQL成功は未主張

## D14: T5の9桁以降の情報保持を別の非0 oracleで反証する

- 背景/証拠: 初稿対象37件は成功したが、rootの「emitで9桁以降を0へ補完」変異がcompile/runtime成功した。全精度の正常fraction fixtureが末尾000だったため、nanosecond化による情報欠落を反証できなかった
- 決定: 初稿変異receiptを別保存し、10..12桁の独立wire・fraction oracleに123456789012を追加する。既存の末尾0保持のfixtureは残し、両OS/変異を修正後snapshotで確認する
- 理由/代替: 桁数が12というだけで全12桁の情報保持を検証したとしない。rootが検出したtest gapをdelegated R1のnit1へ混ぜず、コメント修正とともにT5全差分をR2へ提示する
- 影響: Source F42/F43の事実は変更せず、native通常試験と意味変異の証拠だけを強化する。初稿37件を最終passへ合算しない

## D15: T5の最終snapshotを確定し、cell/NULL保証へ進む

- 証拠: verification/t5-{linux,windows,mutations}.jsonとt5-checks.md。両OS対象38/同4成果物Node無し38、doc12、client全target lint/type、fmt、7意味変異と完全復元後38件再成功。R1 nit1解消後R2指摘0
- 決定: T5だけ完了。初稿37件/生存変異、Source弱いfixtureと訂正後2freshを分離したまま、strict/明示stage/秘密scan/local commit/clean後にT6へ進む
- 理由/代替: 12桁保持を9桁以降が0のfixtureだけで保証しない。Source actual/pure/hostの受理意味とnative合格は別とし、Node互換値/日時正規化を追加しない
- 影響: ISO日時のsecret component owner/field codecが利用可能。NULL/MappingError/Unsupported、wire metadata、SQL clientは残り、親SQL完了やGUIの成功へ読み替えない
