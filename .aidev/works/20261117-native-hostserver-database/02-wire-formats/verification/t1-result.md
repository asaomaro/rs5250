# T1: SQL固定frameと所有境界

- 対象baseline: `4e862da`。共通20byte＋SQL template20byte、CP開始40、u32 ORSとreserved word、単一RPBの3位置、初回のみcorrelation patch、ordered LL/CPを実装した
- root一次照合: 親research F45/F46とSource synthetic 2fresh。request word24の意味は未確認で、nativeは0初期化する。reply+30はopaque値、方式は交渉なしに推測しない。T1では圧縮/VLFを明示拒否し、RLE対応はT5へ残す
- caller-buffer経路は既存allocator observerでnew/count/成功emit/短out拒否を観測しallocation0。request payloadとraw backingは秘密owner、index/native header/実capacityを保持予算へ計上する。保持予算はlogical accountingで物理RSSの測定ではない
- 10件の意味変異はいずれもcompile後runtime失敗。template倍加、bitmap位置、RPB複写欠落、再correlation、emit work欠落、負RC欠落、index無課金、unknown上書き、非scalarへのValueBytes適用、隠れたemit allocationを反証した。sourceを完全復元し通常行列を再実行した（t1-mutations.json）
- allocator fixture前のLinux371/client518は初稿履歴で、最終結果へ混ぜない。最終Linux default372/client519、doc24、compiled Node無し519。合格件数は各run別であり重複を加算しない（t1-linux.json）
- taskcheck R1/R2は各指摘0。独立点検は内部の正確性/規約適合であり、原典や実機確認の代替ではない
- Native SQL実接続・セッション会話・metadata/rows・LOB・transaction/cancel・全workspace/GUI統合はこのtaskで検証していない。物理受信前のframe admissionは後続03 caller責務でありpure parseで二重計数しない
- 最終Windows MSVCもdefault372/client519・doc24、53個のcompiled binaryをNode/npm/npx無しPATHで直接実行して519件成功、ignore0。client examplesとclippy成功（t1-windows.json）。Linuxと同じproduct/test sourceを固定して直列実行した
