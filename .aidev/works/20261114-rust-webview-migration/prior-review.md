# 着手前の対抗レビュー引継ぎ

2026-11-14の会話で、ユーザーの指示により2つのサブエージェントが独立に確認した構想レビューの要旨。正式なaidev review工程の通過記録ではない。製品コード変更と新WebViewでの実機検証は行っていない。

参照元: `../ts5250`、コミット `c4b69ea4dd84aedf6a016b81a8656806d6867157`。下記パスは移行元を起点とする。行番号は参照時点のもの。

| 指摘 | 根拠 | 要件への対応 |
|---|---|---|
| Electron全体／Tauri全体を測らず、軽量化を確定できない | 初期計測はNodeサーバー単体、起動直後約10秒。Tauri比較値は無い | AC2, AC9 |
| 配信originが変わるとWS／RESTの接続先が変わる | `packages/web-ui/src/ws-client.ts:20`、`components/PrinterPane.vue:240` | AC3, AC7 |
| ファイル設定とWeb storageの両方を移行する必要がある | `electron/main.cjs:88`、`packages/web-ui/src/stores/keybindings.ts:184`、`stores/viewSettings.ts:429` | AC4 |
| TS編集層はWeb UIと端末版で共有され、HTTP経由だけの依存ではない | `packages/web-ui/src/components/ScreenGrid.vue:6`、`packages/terminal/src/app/editing.ts:2` | AC10 |
| GUI内へRustを閉じ込めると他の起動形態に移行できない | `packages/server/src/main.ts:369` のMCP stdio、`packages/cli/src/server-process.ts`、`vscode-extension/src/serviceManager.ts` | AC1, AC7 |
| 現行Electronも外部Nodeを実行する。WebView化しても依存は自動で消えない | `electron/main.cjs:167`、`electron/scripts/prepare-app.mjs:18` | AC3, AC9 |
| ネイティブ機能を追加する際の権限境界が未設計 | 現行 `electron/preload.cjs:6` は識別フラグだけを公開 | AC8 |
| IME・キャレット・予約キーはOS/WebViewごとに検証が必要 | `packages/web-ui/src/components/ScreenGrid.vue` のcomposition処理、`composables/useKeymap.ts` | AC-I2〜AC-I5 |
| 印刷・保存・終了は単純な画面表示だけでは互換を保証できない | `PrinterPane.vue:278` の別窓印刷、`electron/main.cjs:286` の子終了、`session-controller.ts:1443` の離脱通知 | AC5, AC6 |

共通結論: 小さな比較試作は妥当。配布・設定移行・通信契約・終了管理の設計を追加し、採否を判断してから製品化とRust移植へ進む。

レビュー中の既存実装に関する追加確認事項: Electronは `--macros` を明示しておらず、サーバー既定のcwd相対保存になる。移行で保存先を棚卸しし、現状の漏れまで踏襲しない。発生条件と実ファイルの所在は未検証であり、利用者ファイルは読み出していない。
