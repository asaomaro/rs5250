# レビュー

## タスク点検ログ

- T2 round1: CHECK ok / FINDINGS 0。native画面metadataの出所・秘匿、現API契約・role/scope・fallbackなし・試験の範囲を確認

- T3 round1 [must]: completion省略と最終カーソル変更による変更欄MF/modulus回避を指摘。各変更欄から最終欄への離脱を既存validation::leavingへ通し、MFとmodulusの複数欄負例を追加して修正 [conv:-]

- T3 round2: CHECK ok / FINDINGS 0。離脱検証の修正・負例、保持の秘匿、completionの所有、HostError通知、元auth storeの失敗時拒否、5タスク計画の受入範囲維持を確認

- T4 round1 [must]: `apply_draft` の `field.start + edit.offset` 検査なし加算を `checked_add` へ修正し過大 offset の負例を追加 [conv:-]
- T4 round1 [must]: 満杯 DBCS Only/Either 末尾 SI での virtual-end completion の Operator 101 誤拒否を最終データ桁後退で修正し回帰テスト追加 [conv:-]
- T4 round1 [must]: `apply_draft` 確定前に全セル走査で DBCS/Unicode 2桁グリフ分断（孤立 Lead/Trail）を拒否するよう修正し負例追加 [conv:-]
- T4 round1 [must]: `ScreenGrid.vue` の `field-completion` 通知を非DBCS欄へ限定し、`draft.ts` でも DBCS completion を拒否して SO/SI・wire との齟齬を解消 [conv:-]
- T4 round1 [should]: `screenForVue` の `field.value` 生成で `shift_out`/`shift_in` を `SO_MARK`/`SI_MARK` へ保持するよう修正 [conv:-]
- T4 round1 [should]: `sendNativeSysReqSubmit` 複数往復の間 `busy` を立てて競合を防止し、`closeSession` で `pendingGuiActivate` を消去 [conv:-]

- T4 round2: CHECK ok / FINDINGS 0。6件の修正（checked_add・満杯DBCS末尾SIのvirtual-end・2桁グリフ分断拒否・DBCS field-completion抑止・SO/SI保持・SysReq busy/pendingGuiActivate消去）と回帰テスト・provenance整合を確認

- cross round1 [must]: サーバーの事前版不一致（HTTP 409 `STALE_DISPLAY`）で `NativeTerminalClient.input()` が生存中セッションを誤切断していた契約不整合を修正し、切断せず `'stale'` を返して次ポーリングで新画面へ追従するよう変更・回帰テスト追加 [conv:-]
- cross round2 [must]: 実サーバーの端末エラー応答形式 `{"error": "STALE_DISPLAY"}` と `NativeApi.decode()`（`code` のみ参照）の不整合を修正し、`/^[A-Z_]{1,64}$/` に一致する `error` も受理・回帰テストを実形式へ更新 [conv:-]

## ラウンド 1（独立最終レビュー）
- 判定: pass（must 0 / should 0 / nit 0）
- 所見: AC1〜AC5・AC-I1〜AC-I5 の実装・検証証拠・未検証の穴（Windows・OS IME・実機・外観ピクセル比較・他プロトコル/ホストサービス）が `test-result.md`・`README.md`・`ui/README.md` に誠実に記録され、通常配信先 `web/` の維持・進捗非加点・Node 非依存・旧形式非互換の規約に適合。D9（`c6e335e`）の `{"error": "STALE_DISPLAY"}` 受理と 409 非切断・非再送が実サーバー実装と整合することを確認。
