# T9変異検証計画（実行前）

author freeze・正常build/意味のあるbaseline後に、実在する分岐へ一変異ずつ適用する。compile failureを検出へ加算せず、runtime assertion failureとbyte完全復帰を記録する。以下は候補で、成功件数を先取りしない。

- Sysreq openの範囲/34先頭/20終端/insert-read保持を壊す
- senderを現在PS先頭欄でなく開始時rowへ固定、またはNull trim/内部Nullの40化を壊す
- EnterのDS同期とResetのPS-only復帰を同一化し、Detached READ/CFを壊す
- CF/SOHをPS表へ誤配線し、SF/WCC1をDS表へ誤配線する
- Sysreq中のeditor operatorでsnapshot解除を省く、または他Aid6のsaved lock復帰を壊す
- Sysreq WTD待機をMessageへ誤分類し、typed X/Enterによる同trial再開を壊す
- pending Sysreq入力をfresh Ledgerへ替え、費用をresetする
- 既読WCC/commandや過去prefix effectsを再処理・再送する
- geometryをsnapshotへ戻す、inactive prefixを捨てる、新visited tailをNullで捏造する
- native v2のactual physical boundをconfig最大値で代替し、未訪問tailを受理する
- public metadataへactive外欄をemit、またはnonDisplay union/whole-glyph閉包を落とす
- 返信/投影/resume失敗後のframe/aux/pending/ledgerを部分commitする

Source例外/inactive情報欠落とnative保全方針の差は事前に区別する。無効/到達不能な変異を私有helperへ人工的に注入して検出数を増やさない。survivorは実挙動を壊す変異かを確認してから回帰資産を補強する。
