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
