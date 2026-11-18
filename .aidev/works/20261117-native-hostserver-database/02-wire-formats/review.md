# レビュー: SQL pure wire（coding記録）

## タスク点検ログ

- T1 R1: CHECK ok / FINDINGS 0。共通count/emit、SQL request/reply、record rangeと所有・予算の差分を別contextが点検した。原典確認はrootの親F45/F46へ分離する
- T1 R2: CHECK ok / FINDINGS 0。既存allocator observerを再利用したSQL caller-buffer試験を含むT1全差分を別contextが再点検した。Source事実・両OS実行・意味変異はrootの別検証であり、正式60 reviewを代替しない

- T2 R1: CHECK ok / FINDINGS 0。borrow属性plan/strict suffixとcodec、same-ledger metadata/raw保持、unknown/duplicate、allocator fixtureを含む差分を独立点検した。原典と実機はroot F47、実行/意味変異は別証拠
- T2 root変異: signed schemaLenをu16へ変える変異が初稿で生存した。短payloadではunsignedでも範囲エラーになるため、i16 MIN/-1に対し十分な65535byte後続を与える独立入力を追加した。独立R1件数へ混ぜず、R2で追加assertionを含む差分を再点検する — 根拠: verification/t2-initial-mutations.json / database_attributes.rs::short_schema_and_invalid_text_are_never_synthesized_as_valid_attributes [conv:verify-by-mutation]
- T2 R2: CHECK ok / FINDINGS 0。negative schemaLenへ十分な後続を与えた追加oracleを含むT2全差分を独立再点検した。最終10変異はrootがruntime失敗とsource完全復元を確認、R1の初稿成功へ遡及しない

- T3 R1: must1 — 旧policyでboundedしたMarkerRowを別の小さいRowBytes policyでencodeする時、with_planで現RowBytesを再検査していなかった。current-policy admissionと出力全不変のoracleを追加する — 根拠: database/request.rs::StatementRequest::with_plan / 親design「予算・秘密と異常系」[conv:-]
- T3 R1: should1 — owner課金oracleはtext.charge()自身とcapacity＋ENTRYだけに依存し、SqlText inline header無課金を反証しなかった。size_of::<SqlText>()を含む独立期待値へ強化する — 根拠: tests/database_request.rs::owned_retention_actual_capacity_redaction_and_atomic_output / D12 [conv:verify-by-mutation]
- T3 R2: CHECK ok / FINDINGS 0。current RowBytes再検査とframeを十分にした新policy oracle、SqlText sizeof＋actualcapacity＋ENTRYの独立期待値を含む全T3差分を再点検した。rootは両不正を含む18意味変異のruntime失敗/完全復元を別に確認した
- T3 root一次最終照合: commit/rollback/cancelへ同じORSを使う初稿を、actual Sourceの82/80/80へ訂正し操作別oracleを追加。R2後の最小差分なのでR3を作らず正式60 reviewの独立確認へ明示引継ぎ — 根拠: 親F48 / D17 [conv:-]
