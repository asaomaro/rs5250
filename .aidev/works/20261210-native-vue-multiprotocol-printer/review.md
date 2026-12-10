# レビュー

## タスク点検ログ

- T1 round1 [must]: `ConfigCard.vue` の `vtEncoding` 選択を `nativeSettingsCapabilities.connectionOptions` 下へ抑止し、`systems.ts` でも非既定の `vtEncoding`/`model3270`/`rescueAction`/`autoStart=false` を明示拒否 [conv:-]
- T1 round1 [must]: `ConfigCard.vue` の `sesForm.terminal` `<select>` に `:disabled="!creating"` を追加し、既存セッション編集時の `kind` 変更を UI 上で抑止 [conv:-]
- T1 round1 [should]: `native-systems.test.ts` に TN3270・VT・5250 プリンターの正常な `updateSession`（既存 `display_options` 保持含む）と非既定オプション拒否の検証を追加 [conv:-]
- T1 round2: CHECK ok / FINDINGS 0。3件の修正とテスト・provenance 整合を確認
