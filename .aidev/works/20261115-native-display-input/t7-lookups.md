# T7 追加探索

アンカーが足りず探索を広げたepisodeを数える。同じ探索で複数methodを開いたことや、確認のための再読・観測run数を別件へ水増ししない。

root 9件:

1. 文字受理後のmove guardと候補commit境界（F76/D35）
2. EndのField5250宣言末・動的末の区別（F78/F79）
3. ECLPSへ委譲されるphysical caret / public setter（F79）
4. hintのlocal保存・CU/CF/IC寿命（F82）
5. EOF内側bypass gateとnoMDT戻り値の扱い（Source4398再読を要した）
6. NumericOnlyとNumericShiftのgetter bit差（F88）
7. network保存と大画面hintの復元・範囲外結果（F90）
8. 完了後AID自身の再検証との時点差（F93）
9. Open許可先頭のmacro書込先とcaret差（F94）

実装agent申告 2件: CU hintをcontrol.rsへ接続、既存edit/dbcs boundsを同owner内で共有。新しい一次照合はrootが実施し、agentは内部実装のみ。

T7追加計11件。T6終了までのwork累積7件に加え、T7終了時点は18件。最終coding承認ではT8以後の追加も含めて集計する。
