# タスク検証

## T1: TN3270・VT・5250 プリンターの基本設定 CRUD 結線
- `ui/src/stores/systems.ts` の `sessionValue()` を `display` (`5250` / `3270`→`tn3270` / `vt`) と `printer` へ拡張。未結線オプション（監視・`transformTo`・`printer`・非既定 `vtEncoding`/`model3270`・`rescueAction`・`autoStart=false` 等）および既存セッションの `kind` 変更は明示拒否
- `ui/src/components/ConfigCard.vue` で `printer` / `3270` / `vt` を選択可能にし、`sesForm.terminal` に `:disabled="!creating"` を追加、`vtEncoding` は未結線設定として抑止
- `PATH=/no-node-runtime <Bun> test ui/test/native-systems.test.ts ui/test/native-provenance.test.ts`: 6 pass / 920 expect
- `cd ui && PATH=/no-node-runtime <Bun> typecheck.ts --noEmit -p tsconfig.json`: exit 0
- T1 独立点検: round 1（must 2 / should 1）を修正、round 2 CHECK ok / FINDINGS 0。進捗台帳は未変更

## T2: TN3270・VT の VersionedFrame 投影とクライアント/入力結線
- `ui/src/native/frame.ts` を新設し、TN3270 `screenFor3270`（データセル側 `PROTECTED` 判定・ANSI 色・wrap フィールド・`HIDDEN` 秘匿）および VT `vtFrameForVue`（スタイル畳み込み・幅2 `HIDDEN` の桁幅維持）を実装
- `ui/src/native/terminal-client.ts` に `connectDisplay()`・`frame` イベント・VT `input_version`/`version` 区別・400 `INVALID_INPUT` 非切断を追加。`vue-session.ts`・`openConfigured.ts`・`session-controller.ts`・`VtPane.vue` を結線し、3270 の送信前 `edits` スナップショットと VT の ASCII/制御文字検査を実装
- `PATH=/no-node-runtime <Bun> test ui/test/native-frame.test.ts ui/test/native-terminal-client.test.ts ui/test/native-provenance.test.ts`: 12 pass / 947 expect
- `cd ui && PATH=/no-node-runtime <Bun> typecheck.ts --noEmit -p tsconfig.json`: exit 0
- T2 独立点検: round 1（must 4 / should 2 / nit 1）を全修正、round 2 CHECK ok / FINDINGS 0。進捗台帳は未変更

## T3: 5250 プリンターの native クライアントと PrinterPane.vue 結線
- `ui/src/native/api.ts` へ `/api/printers` クライアント（`Phase` 7 状態・`judgment` 4 値・`openPrinter`/`printerSnapshot`/`printerDecision`/`closePrinter`）を追加し、`ui/src/native/printer-client.ts` で 1 タブ 1 ハンドル所有・409 非切断/非再送・閉鎖後遅延応答無視を実装
- `ui/src/native/vue-session.ts`・`openConfigured.ts`・`sessions.ts`・`session-controller.ts`・`PrinterPane.vue` を結線し、SCS 帳票の sandboxed iframe プレビュー、`/file` ダウンロード、明示 EOJ 判断（`written`/`cancel`）、HPT 非プレビュー案内、ログアウト/閉鎖時破棄を実装
- `PATH=/no-node-runtime <Bun> test ui/test/native-printer-client.test.ts ui/test/native-provenance.test.ts`: 4 pass / 909 expect
- `PATH=/no-node-runtime <Bun> ui/build.ts`: 公式 Vue 型検査＋Vite ビルド（280 modules）exit 0
- T3 独立点検: round 1（must 2 / should 1）を修正、round 2 CHECK ok / FINDINGS 0。進捗台帳は未変更
