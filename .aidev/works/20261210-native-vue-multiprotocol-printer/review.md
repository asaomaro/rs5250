# レビュー

## タスク点検ログ

- T1 round1 [must]: `ConfigCard.vue` の `vtEncoding` 選択を `nativeSettingsCapabilities.connectionOptions` 下へ抑止し、`systems.ts` でも非既定の `vtEncoding`/`model3270`/`rescueAction`/`autoStart=false` を明示拒否 [conv:-]
- T1 round1 [must]: `ConfigCard.vue` の `sesForm.terminal` `<select>` に `:disabled="!creating"` を追加し、既存セッション編集時の `kind` 変更を UI 上で抑止 [conv:-]
- T1 round1 [should]: `native-systems.test.ts` に TN3270・VT・5250 プリンターの正常な `updateSession`（既存 `display_options` 保持含む）と非既定オプション拒否の検証を追加 [conv:-]
- T1 round2: CHECK ok / FINDINGS 0。3件の修正とテスト・provenance 整合を確認

- T2 round1 [must]: `screenFor3270` の `PROTECTED` 判定をデータセル側ビットも検査するよう修正 [conv:-]
- T2 round1 [must]: `screenFor3270` の `COLOR_3270` を Rust サーバー出力の ANSI インデックス順へ修正 [conv:-]
- T2 round1 [must]: `screenFor3270` でバッファ末尾属性から `(1,1)` へ wrap するフィールドを欠落させないよう修正 [conv:-]
- T2 round1 [must]: `sendNative3270Key` で送信前に `state.edits` と `snapshot.fields` をスナップショットし `carryFields` を引き継ぐよう修正 [conv:-]
- T2 round1 [should]: `vtFrameForVue` で幅2の `HIDDEN` セルを `' '.repeat(width)` で桁幅維持するよう修正 [conv:-]
- T2 round1 [should]: `sendNativeVtInput` の `control` 1バイト ASCII・制御文字除外検査と `terminal-client.ts` の 400 `INVALID_INPUT` 非切断を追加 [conv:-]
- T2 round1 [nit]: `ui/provenance.json` の `VtPane.vue`・`openConfigured.ts`・`session-controller.ts` の `change` 説明文を更新 [conv:-]
- T2 round2: CHECK ok / FINDINGS 0。7件の修正と回帰テスト・provenance 整合を確認

- T3 round1 [must]: `GET /api/printers/{handle}` の `state` 契約を Rust `Phase` 7 状態（`connecting`/`ready`/`waiting_for_output`/`resolving_output`/`closing`/`closed`/`failed`）へ修正 [conv:-]
- T3 round1 [must]: `jobs[].judgment` に `written`/`cancelled` を受理するよう修正し、テストのモックも実サーバー契約（`waiting_for_output`/`ready`/`written`/`flushed`）へ統一 [conv:-]
- T3 round1 [should]: `PrinterPane.vue` のジョブ一覧で `cancelled` を「取消済」として「完了」と区別表示 [conv:-]
- T3 round2: CHECK ok / FINDINGS 0。3件の契約整合修正とビルド・provenance 整合を確認

## 横断点検（cross）
- cross round1: CHECK ok / FINDINGS 1（nit 1: `ui/test/native-session-live.ts` の未宣言プロパティ `vtCols`/`vtRows` を除去し `90cb7d6` で修正・再検証済み）

## 独立最終レビュー
- round1: VERDICT request-changes / MUST 1 / SHOULD 0 / NIT 1
  - [must] `README.md` と `test-result.md` において、Linux WebKitGTK 実 WebView（`terminal-webview-smoke.py --vue`）の確認範囲が既存 5250 回帰のみであること（TN3270・VT・5250 プリンターは `native-vue-client-smoke.py` による実 HTTP 合成対向検証であり、Linux 実 WebView DOM 結合は未実施）を正確に揃えて明記する [conv:-] → `0c32e26` で修正
  - [nit] `PrinterPane.vue` のサイドバー検索入力が `isNativePrinter` 時に `nativeJobs` へ未接続（既存テンプレート流用に伴う軽微事項、差し戻し対象外） [conv:-]
- round2（修正差分再レビュー）: VERDICT approve / MUST 0 / SHOULD 0 / NIT 1
