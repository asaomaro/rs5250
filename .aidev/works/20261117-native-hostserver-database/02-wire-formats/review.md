# レビュー: SQL pure wire（coding記録）

## タスク点検ログ

- T1 R1: CHECK ok / FINDINGS 0。共通count/emit、SQL request/reply、record rangeと所有・予算の差分を別contextが点検した。原典確認はrootの親F45/F46へ分離する
- T1 R2: CHECK ok / FINDINGS 0。既存allocator observerを再利用したSQL caller-buffer試験を含むT1全差分を別contextが再点検した。Source事実・両OS実行・意味変異はrootの別検証であり、正式60 reviewを代替しない

- T2 R1: CHECK ok / FINDINGS 0。borrow属性plan/strict suffixとcodec、same-ledger metadata/raw保持、unknown/duplicate、allocator fixtureを含む差分を独立点検した。原典と実機はroot F47、実行/意味変異は別証拠
- T2 root変異: signed schemaLenをu16へ変える変異が初稿で生存した。短payloadではunsignedでも範囲エラーになるため、i16 MIN/-1に対し十分な65535byte後続を与える独立入力を追加した。独立R1件数へ混ぜず、R2で追加assertionを含む差分を再点検する — 根拠: verification/t2-initial-mutations.json / database_attributes.rs::short_schema_and_invalid_text_are_never_synthesized_as_valid_attributes [conv:verify-by-mutation]
- T2 R2: CHECK ok / FINDINGS 0。negative schemaLenへ十分な後続を与えた追加oracleを含むT2全差分を独立再点検した。最終10変異はrootがruntime失敗とsource完全復元を確認、R1の初稿成功へ遡及しない
