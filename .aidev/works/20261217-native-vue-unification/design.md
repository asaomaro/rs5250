# 設計: 製品Webを既存Vue（ui/dist）へ一本化する

## 1. 方針と設計判断
- 既存Vue（`ui/`）のコンポーネント・store・スタイル・フォントを維持し、足りない結線だけを最小限の差分で追加する。新規画面の作り直しや旧Node互換層の追加は行わない。
- `ui/dist` は `.gitignore` 対象のビルド生成物であるため、Rust 単体・結合試験（`cargo test --workspace`）は未ビルド環境でも通るよう合成静的資産を使う一方、起動確認（`native-smoke.py` / `windows-smoke.ps1` / `aidev smoke`）と WebView 受入試験は Node 無し Bun ビルド済みの `ui/dist` を直接配信して検証する。
- `web/` の削除（AC5）は AC1〜AC4 の全充足と受入取消 0 件を確認した後に行い、削除後の再検証と独立最終レビュー（`review` 工程）で最終確認する。

## 2. コンポーネント・モジュール別設計

### 2-1. 起動確認・既定配信先・文書の `ui/dist` 化（AC1, AC2）
- 既存前提（根拠: `research.md` §2）:
  - Rust 単独 HTTP（`crates/server/src/arguments.rs`）および Tauri（`crates/desktop/src/main.rs`）は `--web-root` を明示必須としており、バイナリ内部に `web/` 既定値を持たない。
  - Linux / Windows 配布パッケージ（`scripts/package-linux.py`, `scripts/package-windows.py`）は既に `--web-root` 既定が `ui/dist` である。
  - `.aidev/config.yml` の `smokeCommands` は `scripts/native-smoke.py`、`scripts/native-authority-smoke.py`、`scripts/native-multiprotocol-live.py --self-check` を呼び出す構成であるため、各スクリプトの既定先を `ui/dist` へ切り替えることで `.aidev/config.yml` のコマンド行を増やさず `ui/dist` 化が完了する。
- 変更対象ファイル:

| ファイル | 変更内容 |
|---|---|
| `scripts/native-smoke.py` | `--web-root` 既定を `ROOT / 'ui/dist'` に変更。`/` 応答で `b'id="app"'` を確認し、Desktop の `vue-ready`（`vue: true, health: true`）を待つ。 |
| `scripts/windows-smoke.ps1` | `$WebRoot` 既定を `ui\dist` に変更。`/` 応答で `id="app"` を確認し、`vue-ready`（`vue: true, health: true`）を待つ。 |
| `scripts/windows-smoke-checks.ps1` | `vue-ready` イベントの厳格 JSON 型検証（配列・truthy 拒否）へ更新。 |
| `scripts/native-authority-smoke.py` | `--web-root` を `ROOT / 'ui/dist'` へ変更。 |
| `scripts/native-multiprotocol-live.py` | `--web-root` を `ROOT / 'ui/dist'` へ変更。 |
| `scripts/native-lifecycle-linux.py` | `--web-root` 既定を `ROOT / 'ui/dist'`、待機イベントを `vue-ready` + `vue-ui` (`role == 'guest'`) へ変更（`native-lifecycle-windows.py` と統一）。 |
| `scripts/native-resource-benchmark-linux.py` | `--web-root` 既定を `ROOT / 'ui/dist'`、待機イベントを `vue-ready` + `vue-ui` (`role == 'guest'`) へ変更（`native-resource-benchmark-windows.py` と統一）。 |
| `crates/server/tests/server.rs` | `repo_foundation_assets_are_served_directly_without_a_frontend_build` を、一時ディレクトリ上の Vue 構成（`<div id="app"></div>` + `/assets/main.js` + `/assets/main.css`）を配信する契約試験へ置換し、`../../web` 依存を除去。 |
| 規約・参照文書 | `AGENTS.md`, `README.md`, `ui/README.md`, `docs/reference/{api-contract-coverage,native-settings-state,native-application-authority,windows-native-verification,native-resource-operations-linux}.md` の `web/` 起動例・記述を `ui/dist` へ更新（`AGENTS.md` 冒頭の未コミット監査依頼と `.aidev/requests/20261205-web-reuse-audit.md` は保持）。 |

- Node 無し PATH での `ui/dist` ビルド再現（AC2）:
  - `PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun ui/build.ts`（公式 `vue-tsc` + `Vite` を Bun 子プロセスとして実行、Node 非使用）で `ui/dist` を再生成し、`PATH=/no-node-runtime /tmp/rs5250-vue-research/bun-linux-x64/bun test ui/test/`（`native-provenance.test.ts` 含む）を通す。

### 2-2. 既存 Vue との操作同等性整理とギャップ結線（AC3）
- 同等・変更・欠落の一覧化（根拠: `research.md` §3・§4）:
  - **既存 `ui/dist` で受入済み（変更不要）**: `T5.ime-{linux,windows}`, `T5.clipboard-windows`, `T5.lifecycle-windows`, `T6.{idle,active,long-run}-windows`, `T13.host-ui-{linux,windows}`, `T13.customization-{linux,windows}`, `T14.{install,update}-{linux,windows}`。また `T5.save-dialog-{linux,windows}` と `T9.scs` と `T13.hllapi` は一時生成 HTML を使用し `web/` 非依存。
  - **仕様変更（既存 Vue 方針へ統一）**: 非保存直接接続フォーム（`web/index.html` の `#terminal-connect` → `/api/terminal`）は元 Vue に存在しないため移植せず、保存セッション（`/api/terminals`）前提へ統一する。VT リサイズは `web/` の数値フォームではなく `VtPane.vue` 既存の `ResizeObserver` 経路（`sendNativeVtResize`）を使用する。
  - **欠落（以下の 3 領域を既存 Vue コンポーネントの最小修正で埋める）**:

1. **関連プリンター結線（`T10.association-failure-*`, `T13.printer-linked-*`）**
   - `ui/src/native/api.ts`:
     - `NativeDisplayOptions`（`associated_printer?: {kind: 'device'; name: string} | {kind: 'session'; session: string}`）を `NativeSession` へ追加。
     - `NativeAssociatedPrinter` 型（`none | device | connecting | unavailable(reason?: 'failed' | 'timeout') | ready(handle, label)`）と `associatedPrinter(connection)`（`GET /api/terminals/{handle}/printer`）を追加。
   - `ui/src/stores/systems.ts`:
     - `sessionValue()` で `associatedPrinter` / `associatedPrinterSession` を許可し `display_options.associated_printer` へ双方向マッピングする。
   - `ui/src/native/printer-client.ts`:
     - 既存の保存プリンター接続（所有ハンドル）に加え、表示端末の関連プリンターハンドルを借用して参照するモード（`owned: boolean`、`owned === false` のタブ閉鎖時は `DELETE /api/printers/{handle}` を送らず表示端末側の寿命へ委ねる）を追加。
   - `ui/src/native/vue-session.ts` / `ui/src/session-controller.ts` / `ui/src/stores/sessions.ts`:
     - 5250 表示端末の接続開始後・ポーリング時に `associatedPrinter()` を確認。
     - `unavailable` + `reason` (`failed` / `timeout`) を受信したら既存の `MSG_ASSOC_PRINTER_ISSUE[reason]`（`opMessages.ts`）を `state.notice` へ設定。
     - `ready(handle, label)` を受信したら表示セッションに `associatedPrinter: {handle, label}` を保持し、関連帳票タブを開く／切り替える操作 `openAssociatedPrinter(sessionId)` を提供。表示端末切断またはログアウト時は関連帳票タブも閉じて本文を消去する。
   - `ui/src/components/EmulatorPane.vue`:
     - `associatedPrinter` が `ready` のときツールバーに「関連帳票」ボタンを表示し、クリックで関連帳票ペインを開く（元タブから端末へ復帰可能）。

2. **5250 拡張スクロールバー・ポインター結線（`T5.extended-*`, `T10.extended-*`）**
   - `ui/src/components/ScreenGrid.vue`:
     - 既存の `.gui-scrollbar` 描画要素に対して、クリック位置（セル座標）から `scrollbar_click`、ポインタードラッグ開始・終了位置から `scrollbar_drag`（独立バー／選択欄付属バーの区別は `NativeView.scrollbars` / `NativeView.selections` の `bar` メタデータから導出）を emit する。
     - 拡張画面（`mouseEvents` または拡張 GUI 要素存在時）のセルクリック／ダブルクリック／ポインター押下で `gui-pointer`（row, column, button, phase, shifted）を emit する。通常入力欄フォーカスや文字選択を壊さないよう、既存の欄クリック挙動と衝突しない条件に限定する。
   - `ui/src/components/EmulatorPane.vue` / `ui/src/session-controller.ts`:
     - `gui-scrollbar-click` → `sendNativeAction(s, {type: 'scrollbar_click', bar, offset}, true)`
     - `gui-scrollbar-drag` → `sendNativeAction(s, {type: 'scrollbar_drag', bar, attached, from, to}, true)`
     - `gui-pointer` → `sendNativeAction(s, {type: 'pointer', row, column, button, phase, shifted}, phase !== 'press')`

3. **`PrinterPane.vue` のネイティブ安全 UI 補完（`T5.print-*`, `T13.printer-manual-*`, `T13.printer-hpt-*`）**
   - `ui/src/components/PrinterPane.vue`:
     - `isNativePrinter` 時の「出力完了 (written)」「取消 (cancel)」ボタン押下で、ネイティブ `<dialog>` 確認モーダルを開く。Esc またはキャンセルボタンで送信せず閉じ、起動元ボタンへフォーカスを戻す。確定ボタンで `decideNative()` を送信する。
     - 「印刷」ボタン実行後、`afterprint`（およびフォールバック）で印刷ボタンへフォーカスを戻す。
     - SCS プレビュー `iframe` の再読み込みボタンと読込失敗表示を追加する。
     - `NativePrinterSummary` の `evicted_jobs`, `abandoned_decision`, `last_decision`, `uncertain`（5xx/通信断時の再送抑止状態）を状態バーへ表示する。
   - 変更した Vue ファイルはすべて `ui/provenance.json` の `current_sha256` と `change` を更新する。`ui/src/styles.css` と `.woff2` は変更しない。

### 2-3. Desktop `--smoke-test` probe の拡張と Vue 実 WebView 検証（AC2, AC3, AC4）
- `crates/desktop/src/main.rs` の `DOM_PROBE` の `document.getElementById('app')` 分岐を拡張し、既存 `vue-ready` / `vue-ui` に加えて以下を固定キー・有界値のみで出力する（本文や任意 JSON を出さない）:
  - `vue-printer-ui`: `visible`/`preview`/`canPrint`/`confirming`/`sent`（真偽値）、`jobs`（整数 `0..=4`）、`focused`（許可リスト ID 文字列のみ）、`downloadPath`（空文字列、または `/api/printers/` で始まり `/file` で終わる長さ 128 以下の ASCII パスのみ許可—現行 `main.rs:528` と同一境界）。
  - `vue-association-ui`: `available`/`terminal`/`printer`/`focused`/`cleared`/`signedOut`（真偽値）、`notice`（`"" | "failed" | "timeout"` の固定列挙のみ）。
  - `vue-vt-size`: `width`/`height`（整数 `1..=8192`）。
- `scripts/terminal-webview-smoke.py` に Vue 向け全シナリオ（5250 キー網羅、拡張欄・スクロールバー・ポインター、TN3270、VT キー・X11 クリップボード貼付・リサイズ、5250 プリンター SCS/HPT/OS 印刷/EOJ ダイアログ、関連プリンター切替・失敗/タイムアウト通知）を実装し、Linux（WebKitGTK + 専用 Xvfb）と Windows（WebView2 + `py.exe`）の両方で実行・合格を確認する。
- `scripts/native-lifecycle-linux.py` と `scripts/native-resource-benchmark-linux.py` を `ui/dist` で再実行し、Linux の寿命・資源計測の証拠を Vue 版へ更新する。

### 2-4. 進捗台帳更新と `web/` 削除の実行順序（AC1, AC4, AC5）
1. **前提確認（AC1〜AC3 充足）**: §2-1（起動スクリプト・smoke・文書更新と Node 無し `ui/dist` ビルド再現）、§2-2（3 ギャップの Vue 結線と `provenance.json` 更新）、§2-3（Linux + Windows 実 WebView 検証および Linux 寿命/資源再計測）を完了する。
   - **停止条件**: 埋まらない機能欠落や再取得不可の経路により受入取消が生じる場合は、その経路を取消・未検証として記録したうえで手順 3（`web/` 削除）へ進まず停止し、利用者へ報告して判断を待つ。
2. **進捗台帳更新（AC4）**: 受入取消 0 件を確認した段階で、`docs/migration/snapshots/before-20261217-vue-unification.json` を保存し、`docs/migration/progress.json` 内の `web/` 依存経路（`research.md` §3 で特定した 37 経路のうち `web/` を指す `implementation` / `integration` / `review` / 判定注記）を Vue 版証拠へ更新する。`python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py` を通し、`progress.json` に `web/` 参照が 0 件であることを確認する。
3. **`web/` と専用コードの削除（AC5）**: AC1〜AC4 の全充足を確認した後に、`web/` 配下 7 ファイル、`crates/desktop/src/main.rs` の `#foundation` 専用 probe 分岐、および `scripts/terminal-webview-smoke.py` の `web/` 専用分岐を削除する。
4. **削除後検証と独立最終レビュー（AC5）**: `web/` 不在の状態で Rust ビルド、Node 無し PATH での `bun ui/build.ts`、`aidev smoke`、および主要 Vue WebView 試験を再実行し全通過を確認する。最後に `review` 工程で独立最終レビューを実施し、`deliver` で着地する。

## 受け入れ基準との対応
| AC | 対応する設計箇所 |
|---|---|
| AC1 | §2-1（起動スクリプト・smoke・Rust 試験・文書更新） |
| AC2 | §2-1（Node 無し PATH での Bun ビルド再現、`native-smoke.py`, `windows-smoke.ps1`, `aidev smoke`） |
| AC3 | §2-2（操作同等性整理・3 ギャップの既存 Vue 結線 + `provenance.json`）, §2-3（両 OS Vue 実 WebView 検証） |
| AC4 | §2-4 手順 1（停止条件）・手順 2（スナップショット保存、`progress.json` 差替え、`--check` + 台帳試験） |
| AC5 | §2-4 手順 3（AC1〜AC4 充足後の `web/` 削除・dead code 除去）・手順 4（削除後再検証・独立最終レビュー） |
