# レビュー記録: 20261217-native-vue-unification

## タスク点検ログ
- T2 (R1, findings 3): [must] `ScreenGrid.vue` `onGridClick` の `press`+`click` 同期連射による `NativeTerminalClient` single-flight 衝突を、`sendNativePointer` 内の逐次 `await` へ修正
- T2 (R1, findings 3): [must] `decideNativePrinter` 非 409 失敗時に `clearContent` で `nativePrinter` が消去され `uncertain` 表示が出ない問題を、`SessionState.nativePrinterUncertain` へ分離して修正
- T2 (R1, findings 3): [should] `openAssociatedPrinter` の並行二重クリックおよび `attach()` 完了前の親表示終了による孤立タブ・リークを、`attachingAssociated` と完了後の親/重複再検査で修正（併せて `ended()` での `stopAssociationPoll` と `.gui-scrollbar` の `@click.stop` も修正）
- T2 (R2, findings 2): [should] `sendNativePointer` が `press` の戻り値（`'accepted' | 'ignored'`）を確認してから `click`/`double_click` を送るよう修正
- T2 (R2, findings 2): [should] `openAssociatedPrinter` 完了後の再検査に `link?.state === 'connected'` と `nativeAssociatedPrinter?.state === 'ready'` を追加し、`onOpenAssociatedPrinter` に `.catch(() => {})` を付与
- T6 (R1, findings 1): [should] `scripts/terminal-webview-smoke.py` の `main()` を Vue 既定・`--account-server` 必須へ整理し、削除済み `#foundation` 依存 CLI フラグを除去（ライブラリ関数は保持）

## 独立最終レビュー
- 実施: 別コンテキスト研究サブエージェント (`ce0ade5c-5d1a-4090-9a8c-c6a7554928f9`)
- 判定: **CHECK: ok / FINDINGS: 0**
- nit 1 件（差し戻しなし）: `scripts/windows-smoke.ps1:276` のアセット欠落エラー識別子 `'foundation_assets_missing'`（機能・検証動作への影響なし）
- AC1〜AC5、Node 無しビルド/起動、既存 Vue 3 ギャップ結線、Linux/Windows 実 WebView 検証、進捗台帳 `web/` 参照 0 件・取消 0 件、`web/` 削除後再検証、安全境界のすべてを合格と確認。
