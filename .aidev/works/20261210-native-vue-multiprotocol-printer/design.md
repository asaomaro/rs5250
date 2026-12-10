# 仕様: 既存VueからTN3270・VT・5250プリンターをnative経路で操作する

## 概要・設計方針
先行 work `20261208-native-vue-terminal` で確立した「元 Vue 直接再利用 + 薄く閉じた native 接続境界（`ui/src/native/`）」を TN3270・VT・5250 プリンターへ拡張する。既存の Rust サーバー API（`/api/settings`・`/api/terminals`・`/api/printers`）をそのまま利用し、旧 WS/REST 互換層・新 UI 再発明・Node.js 依存・旧保存移行を追加しない。

## 対象範囲 / 非対象
- 対象: `ui/src/native/` の API/投影/クライアント境界、元 Vue の `ConfigCard.vue` / `systems.ts` / `openConfigured.ts` / `session-controller.ts` / `EmulatorPane.vue`（3270） / `VtPane.vue` / `PrinterPane.vue` / `sessions.ts` の結線、`ui/provenance.json` の改変ファイル同期、`PATH=/no-node-runtime <Bun> ui/build.ts` による公式 Vue 型検査・Vite ビルド（`ui/dist`）、Bun 単体試験・実 HTTP 合成対向・Linux 実 WebView 検証。
- 非対象: ホストサービス・監視・マクロ・管理画面、プリンターの HPT（ホスト変換）WebView 結合・自動 PDF/自動印刷・表示端末との関連付け自動起動、通常配信先 `web/` の切替と削除、Windows・実機・OS IME の検証、および進捗台帳（`docs/migration/progress.json`）への加点。

## 依拠する既存の事実
- Rust `/api/terminals` の TN3270/VT 公開形式（`VersionedFrame` と `flags` ビット）と接続解決: research F1。
- Rust `/api/terminals/{handle}/input` の `Tn3270Action` / `VtAction`（`input_version` と `version` の区別、409 `STALE_DISPLAY` と先行 work D9 の `error` 固定コード受理）: research F2。
- Rust `/api/printers` の接続・`Summary`/`ReportSummary`・`/preview`（SCS HTML）・`/file`・`/decision`（`written`/`cancel`）・切断契約: research F3。
- 元 Vue の `VtPane.vue` / `PrinterPane.vue` / `ConfigCard.vue` / `EmulatorPane.vue`・各 store の取り込み済み構成と `settingsForVue` の読み取り対応: research F4。

## インターフェース / データ構造
### 1. 設定 CRUD と認可境界（`/api/settings`）
- `ui/src/stores/systems.ts`: `createSession` / `updateSession` で `sessionType: 'display'` (`terminal: '5250' | '3270' | 'vt'`) および `sessionType: 'printer'` を `NativeSession.kind` (`display` | `tn3270` | `vt` | `printer`) へ写像し、認可済み scope（`personal` / `shared`）の版付き PUT で保存する。権限外 scope への昇格や別 scope システム参照は事前拒否する。
- `ui/src/components/ConfigCard.vue`: 種類選択の `printer` と端末種別の `3270` / `vt` を有効化する。未結線の監視（`dtaqwatch` / `msgwatch`）や詳細設定（自動印刷・信頼設定等）は引き続き `disabled`・明示抑止を維持する。

### 2. TN3270・VT 表示投影とクライアント境界（`/api/terminals`）
- `ui/src/native/api.ts`: `NativeTn3270Action`（`text`, `key`, `aid`, `cursor`）および `NativeVtAction`（`text`, `paste`, `key`, `resize`）を型定義する。
- `ui/src/native/frame.ts`（新規）:
  - `nativeFrame(value)`: `VersionedFrame`（`version`, `input_version?`, `rows`, `cols`, `cells`, `cursor`, `input_masked`, `locked`, `insert`, `alternate`）を厳密検証する。
  - `screenFor3270(sessionId, frame)`: `cells` の `FIELD (1<<9)`・`PROTECTED (1<<7)`・`HIDDEN (1<<8)`・色/強調フラグから元 `ScreenGrid.vue` の `ScreenSnapshot`（`cells` と `fields`）を構築する。`HIDDEN` セルは `nonDisplay: true`・`field.hidden: true`・`value: ""` とし本文を露出しない。
  - `vtFrameForVue(frame)`: `cells` を連続する同一スタイルの `VtRunView[][]`（`WsVtFrame` 形式）へ畳み込み、`vtStore.create` / `vtStore.apply` へ渡す。`HIDDEN` ビットが立つセルは `style.hidden = true` かつ文字を空白へマスクして本文を露出しない。
- `ui/src/native/terminal-client.ts`: 5250 の `NativeView` に加え、`protocol: 'tn3270' | 'vt'` の `NativeFrame` を同じ 1 タブ 1 ハンドル所有・世代（epoch）管理による遅延応答無視・ETag ポーリング・409 `STALE_DISPLAY` 非切断（`'stale'` 返却）・通常閉鎖/ログアウト時の `DELETE /api/terminals/{handle}` と内容破棄で扱う。送信版は TN3270 が `frame.version`、VT の `text`/`paste`/`key` は `frame.input_version`、`resize` は `frame.version` を送る（research F2）。
- 入力結線:
  - **TN3270**: `EmulatorPane.vue` の既存 3270 モード（`is5250 === false`）の表示・キー経路をそのまま再利用し、`sendKey` 経由で `session-controller.ts` の `sendNativeKey` へ渡す。`sendNativeKey` は `state.meta?.terminal === '3270'` のとき、変更欄があれば `cursor` 移動 + `text`（または `erase_eof`/`dup`/`field_mark` 等の `key`、非表示欄は未編集なら送らない）を順に送り、最後に `aid`（`Enter`/`Clear`/`PA1..3`/`F1..24`）を `frame.version` 付きで送る。409 `STALE_DISPLAY` では切断せず `MSG_NATIVE_DISPLAY_CHANGED` を通知し再送しない。
  - **VT**: `VtPane.vue` の `send()` と `scheduleResize()` が `client.kind === 'native'` のとき、`VtAction`（`text`/`paste`/`key`/`resize`）を `sendNativeVtInput` / `sendNativeVtResize` 経由で送る。409 `STALE_DISPLAY` では切断せず `MSG_NATIVE_DISPLAY_CHANGED` を通知し再送しない。

### 3. 5250 プリンタークライアントと UI 結線（`/api/printers`）
- `ui/src/native/api.ts`: `openPrinter`, `printerSnapshot`, `printerDecision`, `closePrinter` を追加。
- `ui/src/native/printer-client.ts`（新規）: 1 タブ 1 ハンドル所有、世代管理による閉鎖後遅延応答無視、ポーリング、明示 EOJ 判断（`written` / `cancel`、409 `STALE_JOB`/`PRINTER_BUSY` は切断せず再送しない）、通常閉鎖・ログアウト時の `DELETE /api/printers/{handle}` とローカル帳票一覧消去。
- `ui/src/native/vue-session.ts` & `ui/src/composables/openConfigured.ts`: `sessionType === 'printer'` を `openNativePrinter` へ結線し、`sessionsStore` へ `isPrinter: true` かつ `nativePrinter` 状態（`handle`, `jobs`, `lastDecision`）を持つタブを登録する。認証 `identity` 変更時は全 5250/3270/VT/プリンタータブと進行中接続を同期破棄する。
- `ui/src/components/PrinterPane.vue`: native プリンター時、受信 `jobs` 一覧を選択でき、SCS 帳票（`format === 'scs'`）は sandboxed `<iframe :src="/api/printers/{handle}/jobs/{id}/preview">` でプレビュー表示し、ファイル取得リンク（`/file`）と明示 EOJ 判断ボタン（「出力完了 (written)」/「取消 (cancel)」）を提供する。HPT 帳票（`format === 'host_transformed'`）はプレビュー不可表示とし `/file` 取得のみ案内する（HPT WebView 結合は非対象・未確認）。旧 `/api/spool/.../pdf` への呼出しは native 時は抑止する。

## エラー処理 / 異常系
- 認証失効・ログアウト時は `authStore.identity` の同期 watch で全 5250 / 3270 / VT / プリンターの進行中接続・タブ・画面・帳票参照を即座に破棄し `DELETE` を送る。タブ閉鎖・ログアウト後のフォーカス復帰は既存の `workspaceStore.closeSession` と `App.vue` の遷移経路（生存タブ・ランチャー・サインイン画面）をそのまま維持し、閉鎖済みタブへ遅れて届いた応答は世代不一致で無視する。
- 409 `STALE_DISPLAY`（3270/VT）・409 `STALE_JOB` / `PRINTER_BUSY`（プリンター）はセッションを切断せず最新 snapshot へ追従し、自動再送しない。
- ネットワーク断・5xx 等の結果不明時は再送せずハンドルを退役・切断表示する。
- 任意サーバーメッセージは露出せず、`/^[A-Z_]{1,64}$/` の固定コードのみ扱う。

## 受け入れ基準との対応
- AC1: `ui/provenance.json` の全改変ファイル同期、`ui/test/native-provenance.test.ts`、`PATH=/no-node-runtime <Bun> ui/build.ts`（公式 Vue 型検査 + Vite `ui/dist`）で確認する。
- AC2: `ui/test/native-systems.test.ts` / `native-api.test.ts` / 実 HTTP smoke で 5250/3270/VT/Printer の CRUD・認可 scope 境界・失効・未結線抑止・任意メッセージ非露出を確認する。
- AC3: `ui/test/native-frame.test.ts` / `native-terminal-client.test.ts` / 実 HTTP 合成対向で TN3270・VT の表示・非表示セル秘匿・入力・409 非切断・切断・ログアウトを確認する。
- AC4: `ui/test/native-printer-client.test.ts` / 実 HTTP 合成対向で 5250 プリンターの接続・SCS 受信・プレビュー/ファイル URL・明示 EOJ 判断・切断・ログアウト時消去を確認する。
- AC5: `terminal-webview-smoke.py --vue`（Linux WebKitGTK + 専用 Xvfb）で `ui/dist` の 5250 回帰および新規経路を確認し、Windows・実機・OS IME・HPT WebView 結合の未確認と進捗非加点を明記する。
- AC-I1: `openConfigured.ts` / `vue-session.ts` の単体・実 HTTP 試験で TN3270・VT・プリンターのタブ開閉と切断/ログアウト時の回線・内容破棄を確認する。
- AC-I2: `native-terminal-client.test.ts` / `native-printer-client.test.ts` で結果不明・切断・409 競合時に自動再送しないこと、および EOJ 判断が明示操作のみで送信されることを確認する。
- AC-I3: `session-controller.ts` / `VtPane.vue` の結線と単体・実 HTTP 試験で 3270 キー/AID と VT 打鍵/特殊キー/貼付が native API へ届くことを確認する。
- AC-I4: `native-terminal-client.test.ts` / `native-printer-client.test.ts` / `terminal-webview-smoke.py --vue` でタブ閉鎖・ログアウト時のフォーカス復帰と閉鎖済みタブへの遅延応答無視を確認する。
