# レビュー記録

## タスク点検ログ
- T1 round1: 指摘なし。One/Two/Four shape・全span秘匿・検索/row/静的form・予算とpaired試験を独立点検
- T2 round1: 指摘なし。保持shape/creationの分離、有限な未解決progress参照、全caller/数値/予算を独立点検
- T3 round1: 指摘なし。private frame/constructor/query、count→emit、共有Budget、retained/working・owner/caller上限と秘匿を独立点検
- T4 round1: 指摘なし。WTD/SF/位置/属性、zero-WCCのIC/MC制御、noalloc共有GDS core、run境界、atomic費用とD13の限定例外を独立点検。点検開始後の作者最終0-sentinel補正を含む差分で確認
- T5 round1: [must] WCC2複合effectsがAlarm→MWoff→MWonで、原典MWoff→MWon→Alarmと逆。root一次資料確認F36を渡した独立点検がcontrol.rsを指摘。MWoff→MWon→Alarmへ修正し、直接assertと変異を追加。round2で解決を確認 [conv:-]

## rootの一次資料・所有元点検
- T5: Cancelのread_pending flag解除と、空bodyのGDS6/7のprocessCommand文脈resetが不足していた。F36の原典に揃える。独立taskcheck round1の1件とは別のroot確認
- T5: Cancelの固定byte列生成を既存GDS builderへ揃え、D15の所有元を一つにする

- T5 round2: 指摘なし。WCC順序修正とroot補足のCancel/空GDS6・7/builder利用を含む最終差分で、rollback・所有・累積費用・固定診断を再点検
