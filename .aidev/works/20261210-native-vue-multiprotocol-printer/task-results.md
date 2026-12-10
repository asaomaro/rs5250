# タスク検証

## T1: TN3270・VT・5250 プリンターの基本設定 CRUD 結線
- `ui/src/stores/systems.ts` の `sessionValue()` を `display` (`5250` / `3270`→`tn3270` / `vt`) と `printer` へ拡張。未結線オプション（監視・`transformTo`・`printer`・非既定 `vtEncoding`/`model3270`・`rescueAction`・`autoStart=false` 等）および既存セッションの `kind` 変更は明示拒否
- `ui/src/components/ConfigCard.vue` で `printer` / `3270` / `vt` を選択可能にし、`sesForm.terminal` に `:disabled="!creating"` を追加、`vtEncoding` は未結線設定として抑止
- `PATH=/no-node-runtime <Bun> test ui/test/native-systems.test.ts ui/test/native-provenance.test.ts`: 6 pass / 920 expect
- `cd ui && PATH=/no-node-runtime <Bun> typecheck.ts --noEmit -p tsconfig.json`: exit 0
- T1 独立点検: round 1（must 2 / should 1）を修正、round 2 CHECK ok / FINDINGS 0。進捗台帳は未変更
