# レビュー: SQL pure wire / metadata / rows

## タスク点検ログ
- [must][conv:-]（移行元paired-artifact-sync違反） T1 retain_parameter→record_sliceがT7の共有backing実capacity再検査を通らず、小さいviewで旧policyの大きいallocationを保持できた / 対応: scalar/record両viewの共通入場核へkind別実capacity＋個別view capを集約し、Frame/Expanded/Row・空view・spare capacity・拒否時ledger不変の境界を追加（cross・ラウンド1）
- [should][conv:-]（移行元verify-by-mutation参照） LobReply初回parseのDATA ChunkBytes検査が独立に反証されていなかった / 対応: Graphic宣言2/実body4をChunkBytes3で拒否・4で受理し、失敗retention完全復元を確認（T9・ラウンド1）
- [should][conv:-]（移行元verify-by-mutation参照） request.rsの現在RowBytes負境界がValueBytes負境界と重なり、行幅検査の削除を独立に捉えられなかった / 対応: 2field・stride8/単値4・RowBytes4/ValueBytes4へ分離し、requestとBindingPlanのcount/encode拒否・caller出力不変を確認（T8・ラウンド1）

- T1 R1: CHECK ok / FINDINGS 0。共通count/emit、SQL request/reply、record rangeと所有・予算の差分を別contextが点検した。原典確認はrootの親F45/F46へ分離する
- T1 R2: CHECK ok / FINDINGS 0。既存allocator observerを再利用したSQL caller-buffer試験を含むT1全差分を別contextが再点検した。Source事実・両OS実行・意味変異はrootの別検証であり、正式60 reviewを代替しない

- T2 R1: CHECK ok / FINDINGS 0。borrow属性plan/strict suffixとcodec、same-ledger metadata/raw保持、unknown/duplicate、allocator fixtureを含む差分を独立点検した。原典と実機はroot F47、実行/意味変異は別証拠
- T2 root変異: signed schemaLenをu16へ変える変異が初稿で生存した。短payloadではunsignedでも範囲エラーになるため、i16 MIN/-1に対し十分な65535byte後続を与える独立入力を追加した。独立R1件数へ混ぜず、R2で追加assertionを含む差分を再点検する — 根拠: verification/t2-initial-mutations.json / database_attributes.rs::short_schema_and_invalid_text_are_never_synthesized_as_valid_attributes [conv:-]（移行元verify-by-mutation参照）
- T2 R2: CHECK ok / FINDINGS 0。negative schemaLenへ十分な後続を与えた追加oracleを含むT2全差分を独立再点検した。最終10変異はrootがruntime失敗とsource完全復元を確認、R1の初稿成功へ遡及しない

- T3 R1: must1 — 旧policyでboundedしたMarkerRowを別の小さいRowBytes policyでencodeする時、with_planで現RowBytesを再検査していなかった。current-policy admissionと出力全不変のoracleを追加する — 根拠: database/request.rs::StatementRequest::with_plan / 親design「予算・秘密と異常系」[conv:-]
- T3 R1: should1 — owner課金oracleはtext.charge()自身とcapacity＋ENTRYだけに依存し、SqlText inline header無課金を反証しなかった。size_of::<SqlText>()を含む独立期待値へ強化する — 根拠: tests/database_request.rs::owned_retention_actual_capacity_redaction_and_atomic_output / D12 [conv:-]（移行元verify-by-mutation参照）
- T3 R2: CHECK ok / FINDINGS 0。current RowBytes再検査とframeを十分にした新policy oracle、SqlText sizeof＋actualcapacity＋ENTRYの独立期待値を含む全T3差分を再点検した。rootは両不正を含む18意味変異のruntime失敗/完全復元を別に確認した
- T3 root一次最終照合: commit/rollback/cancelへ同じORSを使う初稿を、actual Sourceの82/80/80へ訂正し操作別oracleを追加。R2後の最小差分なのでR3を作らず正式60 reviewの独立確認へ明示引継ぎ — 根拠: 親F48 / D17 [conv:-]

- T4 R1: must1 — DiagnosticReply::parseで旧policyのenvelopeを渡すと現在のFrame/Expanded/Row capを再検査しなかった。索引確保前のphysical cap照合と別policy拒否テストを追加する — 根拠: database/diagnostic.rs::DiagnosticReply::parse / 親design「予算・秘密と異常系」[conv:-]
- T4 R1: must1 — SQLSTATE検証は不正な非ASCIIが15byteへ展開される場合を含まず固定40workとした。decoded_len事前照合又は最大出力量の課金と、境界work/非ASCII展開oracleを追加する — 根拠: database/diagnostic.rs::validate_sqlca / strict::StrictCodec::decode_into [conv:-]
- T4 root oracle: 初稿のOperationWork1は初回countだけで失敗するため後続pass無課金を反証しなかった。利用可能7/27/28（初期work1を含む設定8/28/29）へ強化し、元の不正を含む18変異をrootがruntime失敗/完全復元で確認した — 根拠: D21 / verification/t4-mutations.json [conv:-]（移行元verify-by-mutation参照）
- T4 R2: CHECK ok / FINDINGS 0。current physical cap再検査、不正stateのcount先行拒否、初期workを独立に含めた後続変換pass oracleを含む全T4差分を再点検した。rootのSource/pure/live/両OSは別証拠であり、正式60 reviewを代替しない
- T4 root lint補正: R2後のLinux Clippyが3801/2/3 OR patternを拒否したため、同じ集合のinclusive rangeへ1行変更。R3を作らず正式60 reviewへ明示引継ぎ、初回失敗receiptを別保存し最終検証を再実行する — 根拠: D22 / verification/t4-before-lint-correction-linux.json [conv:-]

- T5 R1: must1 — RequestEncodingは旧上限で作ったcanonical要求を現在のLogicalCodepoints capへ再照合せず、2CPからcap1でもplain/RLEのcount/emit/ownedが成功する。current CP数checkと拒否/出力不変oracleを追加する — 根拠: database/wire.rs::OwnedRequest::check_canonical / RequestEncoding::select / RequestPlan::encoded_len [conv:-]
- T5 root oracle: 元logical requestはFrame capを使う契約に対し、Expanded/Row/Value/Chunk各1でPlain/RLEが成功する独立caseを追加し、candidateをpub codecへ誤再利用する変異のruntime失敗を確認した。R1件数と分離する — 根拠: D30 / verification/t5-mutations.json [conv:-]（移行元verify-by-mutation参照）
- T5 R2: CHECK ok / FINDINGS 0。現在LogicalCodepoints上限の再検査、cap1拒否/exact2成功、Frame/Expanded分離を含む最終7file全差分を再点検した。rootは29変異runtime失敗とsource完全復元を別確認し、原典・実機・両OSも独立証拠として扱う


- T6 R1: must1 — 初回parseは非arrayのLOC幅にもValueBytes上限を適用するが、DescriptorSet::check_current_limitsはScalarだけを対象にしていた。4byteの各LOCにcurrent cap4成功/3拒否を直接setとreplyの両経路へ追加し、初回との一致を検証する — 根拠: database/format/parse.rs::validate / database/format.rs::DescriptorSet::check_current_limits [conv:-]（移行元paired-artifact-sync違反）
- T6 R1: should1 — 冒頭参照は親research F52と子decisions D33を未修飾で混在させた。親workと子02-wire-formatsの文書パスを明記する — 根拠: database/format.rs冒頭 / comment-provenance「規約」3 [conv:-]（移行元comment-provenance違反）

- T6 root変異: OperationWork4だけでは後続input2pass無課金でも出力byte課金に足りず失敗し、該当mutantが生存した。初期work1を含むcap5/7/8拒否・9成功へ強化して再検証する — 根拠: D38 / verification/t6-initial-mutations.json / tests/database_format.rs::operation_work_exhaustion_during_conversion_keeps_caller_output_unchanged [conv:-]（移行元verify-by-mutation参照）

- T6 R2: CHECK ok / FINDINGS 0。LOCの初回/現在cap一致、親/子参照、後続変換passとUTF8出力を反証するwork境界oracleを含む全T6差分を別contextが再点検した。24変異のruntime失敗/完全復元と両OSの実行、原典pure/liveの事実照合はrootの別証拠であり、正式60 reviewを代替しない


- T7 R1: CHECK ok / FINDINGS 0。row owner/固定layout copy/privateLOC、role別scalar共有kernel、累積rows proxy、共有envelope actual backing/index上限とformat snapshot同期を含む差分を独立点検した。原典F54/F55とSource実機/両OS/意味変異はrootの別検証であり、正式60 reviewを代替しない

- T7 root oracle: public scalar wrapperをMarkersへ変える不正と、初回DATA stride RowBytes照合を落とす不正が生存した。columns/markers差分policyとmetadataが許容される中でのDATA stride4成功/5拒否を追加し、実装不正の再導入を反証する — 根拠: D45 / verification/t7-initial-oracles.json [conv:-]（移行元verify-by-mutation参照）

- T7 root変異: EOF付きrow0の値だけではEOF時row_count0を返す不正を反証できなかった。batch/blockの件数とRLE EOFの件数も独立に確認する — 根拠: D46 / verification/t7-initial-mutations.json [conv:-]（移行元verify-by-mutation参照）

- T7 R2: CHECK ok / FINDINGS 0。公開Column/Marker差分、DATA strideの独立負境界、完全header後のbody欠落の優先/rows0/retention不変、EOF batch/block件数とRLE EOFを強化した全T7差分を再点検した。rootの30意味変異runtime失敗/復元と両OS/Source照合は別証拠として残し、正式60 reviewを代替しない


## ラウンド1（2026-11-18T06:35:52Z）

正式review対象は20172de3b0d9bbb23552af7c7e85ea025fb8c987..a64ef26の子02差分。aidev coverageはfamily AC7件/design7/tasks7・gap0/no_ac0。兄弟03〜06のtasks未作成を、子02で実装済みという意味に解釈していません。

- 要件適合: 親tasksの02と子T1〜T9のpure担当範囲に対し、要求/属性/診断/RLE/3format/2row/binding/LOBと共有scalarへの結線を確認。親AC全体の認証済み会話/台帳/stream/tx/cancel/実機/UIは後続のまま明記されている
- 価値適合: 新規native APIからSQL/値/予算を明示でき、型/NULL/mapping/unsupported/単位を黙って変換せず後続consumerへ渡す基盤になっている。旧Node API/config/JS値互換や初回移行は導入していない。native SQL実行完成とは評価していない
- 正確性: 根拠付きの未解消指摘なし。rootが一次資料/既存receiptとの事実照合を担当し、別contextは内部の所有/上限/全span/原子emit・保守性をreadonlyで点検。両OS全workspaceと意味変異/crossの証拠はtest-resultへ分離
- 規約適合: Sourceのコード/表現はscratchに留め、native独自のowner/checked layoutへ起こす。秘密/実識別子/raw/実機画面を追跡せず、暗黙format/Serialize/Cloneを封じる。pure defaultへのI/O逆依存・公開LOC権限・stdout診断は追加していない
- 保守性: 課金/CP frame/strict scalar/numericの所有元を再利用し、T8 ScalarPlanとcross checked_view_rangeで対になる規則を共有した。通常/Source/live/GUI/未対応の境界はdecision/test-resultから辿れる

独立補助の最終結果:

```text
CHECK: ok
FINDINGS: 0
```

このラウンドのmust/should/nitはいずれも0。coding内のtask/cross指摘は上節の履歴として保持し、正式reviewの件数へ加算しません。

### 正式reviewへ保留した点の確認

- D17: rootがactual JDTransactionManager.commit/rollbackとAS400JDBCConnectionImpl.cancelを再度直読し、requestの82/80/80と一致することを確認。独立補助もoperation別bitmapと最終差分を内部点検した
- D22: 0x3801/3802/3803のOR集合と閉区間0x3801..=0x3803が同一で、count側のis_diagnosticとも一致している
- D57: bindingとdimensionsのclass/method参照コメントがF56/F57とD49〜D51へ辿れ、実装の意味を変更していない。rootは参照したactual class/methodの実在も再確認した
- T3変異件数の時点整理: 上のR2ログの18件は当時の確認を残す。その後のD17反映を含む最終snapshotのverification/t3-mutations.jsonは20件で、全runtime失敗/source復元をこのreview時に確認した。初回/途中値を最終20件へ遡及改変しない

### レビュー補助と後続

差分が大きく、request/reply・shared backing/codec・予算が複数moduleへ跨ぎ、圧縮/原子的emitの流れも非自明なのでwalkthrough.mdを作成する。これは確定コードの読解補助で、Source fidelityやnative接続検証の代替ではない。

03は認証済みDatabase handoff・準備済みcontext/registry・statement/result会話を実装し、同一envelopeの診断/rows/LOBをbody再コピー/RLE再展開なしで同時利用するseamを確認する。04のLOB/stream、05のtx/cancel、06のprobe/live/docsと親統合は未完了。Windows GUI/mac等はtest-resultの穴を引き継ぐ。


### 条項タグの登録範囲

review承認時、CLIは移行元のpaired-artifact-sync/verify-by-mutationを当repoのlocal登録idとしては見つけられない警告を出しました。convention statusで当repoの登録0を確認したため、local convタグは[-]に揃え、元の移行元条項名と違反/参照の区別は本文に残しました。comment-provenanceの旧記述も同じ扱いです。所見・件数・実装判定は変えていません。

規約として読んだ実体は、参照checkout `../ts5250` の `.aidev/conventions/{paired-artifact-sync,verify-by-mutation,comment-provenance,measurement-sanity,test-input-shape}.md`です。これらを当repoの新しい検証中条項として登録したり、移行元の効果測定baselineを当repoの実績へ転記したりしていません。
