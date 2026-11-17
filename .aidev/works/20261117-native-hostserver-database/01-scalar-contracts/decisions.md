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
