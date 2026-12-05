# Web資産の再利用監査（2026-12-05）

## 結論

現在の製品Webは既存Vueのコンポーネントを再利用してRust APIへ接続し直したものではない。`web/index.html`、`web/assets/{app.js,terminal.js,terminal-screen.js,printer.js,app.css,terminal.css}`の7ファイルを新規作成し、認証・接続・表示・入力・帳票のブラウザー側制御を再実装している。現在のWebから元VueのApp、ScreenGrid、stores、session-controllerをimportする経路はない。

旧API・旧保存形式の互換維持をしない方針と、既存Vueの画面・制御を再利用しない判断が混ざっていた。前者の利用者指示は確認できるが、後者の全面置換を利用者が明示承認した根拠は、今回参照した発言・記録から確認できない。自律的に承認されたdesignやreviewを利用者による明示承認と扱わない。

## 対象と確認方法

- Rust版の対象HEAD: `68d537a810ec7d2077138238f92187be6047b896`
- 移行元の対象HEAD: `c4b69ea4dd84aedf6a016b81a8656806d6867157`（現在の移行元HEADも一致）
- 移行元は読取のみ。秘密・実機・利用者設定を読まず、製品コードを変更しない
- 元のApp、ScreenGrid、EmulatorPane、PrinterPane、VtPane、LoginView、SettingsForm、auth/systems/workspace stores、session-controller、session-link、ws-client、外観状態と関連試験の実装を、現Webの入口・import・イベント・描画・通信・CSSと照合した
- `git log --reverse --format='%h %aI %s' -- web`で導入履歴を確認。7資産と元web-ui/src・publicのファイルハッシュを照合し、ファイル全体が一致する資産は0。これは逐語一致の検査であり、部分的なコードの類似やアルゴリズムの参照がないことを証明するものではない

## 再実装した範囲

| 利用経路 | 移行元の所有元 | 現Rust版の所有元・相違 |
|---|---|---|
| 画面枠・接続先選択 | `App.vue`、`LauncherPane.vue`、`WorkspaceNode.vue`、workspace/systems stores | `web/index.html:15`と`terminal.js:466`以降のformとselect。元のVueコンポーネントや分割・タブの状態管理を再利用していない |
| サインイン・失効・ログアウト | `LoginView.vue:1`、`stores/auth.ts:1`、`AccountPopover.vue` | `app.js:13`以降のDOM取得、`publishAccess:78`、submit/logoutイベントで新規管理。新APIへの接続変更に加え、画面と状態管理自体も置換 |
| 端末通信・接続状態 | `session-controller.ts:1`、`session-link.ts`、`ws-client.ts:64`、sessions store | `terminal.js:64`以降のmodule状態、`request:165`、`refresh:349`、`apply:385`。WebSocketと既存状態管理を使わず、fetch・ETag・160msのpollingへ置換 |
| 5250の画面・罫線・窓・選択・スクロールバー | `ScreenGrid.vue:1`、同`:5429`以降のDOM/input描画、`EmulatorPane.vue` | `terminal-screen.js:22`以降のCanvas描画と固定10×20セル、`index.html:89`付近のCanvas・textarea。元の描画コンポーネントを流用していない |
| キー・IME・貼付・ポインター・フォーカス | `ScreenGrid.vue:2176`以降、同`:3415`以降、`EmulatorPane.vue`とkeymap/cursor composables | `terminal.js:568`以降のcomposition/input/paste/keydownと`:655`以降のpointerイベントを新規実装。確定した操作をRustへ送る。編集規則のRust所有は設計判断だが、ブラウザー側制御も新しくなっている |
| TN3270・VTの表示と操作 | `EmulatorPane.vue`、`VtPane.vue:1`とvt store | `terminal-screen.js:191`の共通Canvasと`terminal.js:609`以降のキー変換。VTの元のDOMによる履歴表示・ペイン寸法測定は流用せず、新画面は行列をフォームで指定 |
| 帳票選択・プレビュー・保存・印刷・判断 | `PrinterPane.vue:1`、`ReportText.vue`、session-controllerのプリンター操作 | `printer.js:104`以降でiframeプレビュー、`:145`以降でfile取得、`:227`以降でdialog/判断、`:299`でiframe印刷。ReportText・既存PDF操作・表示設定を流用していない |
| テーマ・フォント・見た目 | `DesignMenu.vue`、`ViewSettingsMenu.vue`、appearance/viewSettings stores、元のスタイル | `app.css:1`、`terminal.css`、`app.js:29`、`terminal-screen.js:2`で独自に定義。テーマ選択はページ内だけ、フォント・セル寸法は固定。元のメニューや保存処理は流用していない |

この分類は監査の説明用であり、進捗台帳の分類数・重み・受入状態を変更しない。

## 再利用・参照と呼べる範囲

現Webは既存RustのDisplaySession、版付き入力、マスク済みセル、TN3270/VTの公開表示、SCS由来HTMLとプリンターAPIを利用している。`terminal.js`のimportは現Webの3モジュール、`printer.js`のimportは現Webのappだけで、元Vueの直接再利用ではない。

`20261119-native-tn5250-webview-capabilities/research.md` F5には元UIガイドの窓装飾・IMEアンカー・ヒット判定を参照した記録がある。下層の端末処理はTypeScript/ACSとの照合を伴うRust移植であり、全プロトコルのロジックまで資料なしに新発明したという結論ではない。ここで確認した再実装はWebのコンポーネント・状態・描画・イベント・通信である。

## 判断の経緯と承認範囲

1. 当初は既存Vueの配信を採用していた。`20261114-native-server-foundation/design.md`は既存distを引数で受け取り、Vueの空状態を実WebViewで確認する設計。末尾の「Vueビルドの置換はユーザー回答により別途計画する」は将来の条件で、回答を受領したという証拠ではない。
2. 利用者はTauri採用・Node依存排除、および旧API/保存形式の互換・初回移行不要を指示した。これらだけではVueの画面・入力・状態管理の全面再実装を明示承認したことにならない。
3. `20261115-native-fresh-install/decisions.md` D5は、旧Vueを起動する空bootstrap APIの撤去に合わせて小さなfoundation画面を新設すると判断。commit `c4290ed`（11月15日）で現在のWeb基盤を導入した。空の旧API応答の撤去と、既存Vueの新APIへの付け替えは区別して検討できた。
4. commit `650d7f1`（11月20日）でCanvasの5250表示・入力、`1db4d5d`で認証付き保存端末、`1b27e09`でTN3270/VT、`557f052`で帳票、`4f7630a`で関連帳票を新Webへ追加した。これらは新規Web内の機能完成の記録で、既存Vueの再利用を証明しない。
5. 現在の`web/`を通常起動に使うためNodeは不要。一方、Vueのビルド済み静的資産も実行時Nodeなしで配信できる。元のVueはVite/vue-tsc等をビルド時に使うため、ビルド時Nodeの扱い・既存UIの再利用・旧API互換の廃止をそれぞれ区別する必要がある。新APIへ接続することだけを理由にUI全体の作り直しが必須とは判断できない。

全面置換を許可した利用者回答の原文は未確認。調査対象のdesign/review承認はautonomousの工程記録であり、明示承認の代わりにしない。

## 機能・品質・外観の差と検証の限界

- ソースで確認できる未提供の元UI経路: 複数タブ・ペイン分割、システム/セッション設定のCRUD画面、キー割当・マクロ画面、外観・表示設定の各メニュー、ホストサービスの各操作画面。これは再実装済みと数えず、現Webに未結線の機能として区別する
- 元ScreenGridには矩形・複数行・DBCS貼付など個別の制御と試験がある。現Webのpaste専用handlerはVTだけで、5250入力はinput/compositionからRustへ送る別経路。通常の貼付がすべて不可能とは断定しないが、元の欄分配・選択・貼付操作との同等性は今回確認していない
- 帳票のPDF取得は元PrinterPaneに専用操作があり、現WebはHTML/HPTファイル取得とiframeのOS印刷。OS印刷先としてのPDFと、元の専用PDF取得ボタンを同じ機能と扱わない
- 外観はソース構造上も異なる。元Appのワークスペース/タブとScreenGridのDOM/inputに対し、新画面は中央の接続panelとCanvas。色変数・メニュー・書体選択・セル寸法も独自定義。画面を変更せずAPIだけ付け替えたものではない
- 既存の両OS実WebView試験は新画面の固定対向入力・罫線・マスク・失効等を検証している。元Vueとの機能・品質・外観の全面比較試験ではない。多数の新画面テスト合格を「元Vueと同等」としない
- 今回は両画面の実スクリーンショット比較、OS IME、クリップボードの再測定、実機接続、新規製品試験を実施していない。操作感・画素・アクセシビリティ・性能を含む品質の優劣や完全な欠落一覧は未確認。source確認と過去の実測記録を区別する

## 今回行ったことと今後の境界

調査結果の記録だけで、Web削除・Vueへの切替・製品コード変更・進捗加点はしていない。2026-12-05追加のVue再利用規約に従い、修正案は既存コンポーネントを残してRust APIへ接続する範囲、変更が必要な箇所、操作/外観への影響、既存の受入証拠への影響を示して判断する。再実装の継続や製品破棄を本監査だけで承認済みと扱わない。

## 記録の点検

- 実装者と別コンテキストで現Web7資産・元Vue主要実装・初期design・D5を独立照合し、CHECK ok / FINDINGS 0
- `python3 scripts/migration-progress.py --check`と`aidev verify --strict`、ステージ差分の空白検査を実施。監査文書のみのため製品ビルド・GUI試験を重複実行しない
