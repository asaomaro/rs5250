# 調査: Rust移行の境界とWebView比較の成立条件

## 調査の問い

- Q1: 現行の機能・提供形態・公開契約・依存の境界はどこか
- Q2: WebViewへ同じ画面を載せるために何を維持する必要があるか
- Q3: 保存先・暗号化・終了・権限にどの既存契約があるか
- Q4: 操作互換性をどう確認し、どの既存検証を使えるか
- Q5: この環境でRustとWebViewの試作をビルド・実行できるか
- Q6: OSごとの方式、配布、UI操作の規範は何か

## 判明した事実

パスは特記が無ければ移行元 `../ts5250`、コミット `c4b69ea4dd84aedf6a016b81a8656806d6867157` 起点。内部実装の索引調査は2サブエージェントへ委譲し、主エージェントはCLI引数、health応答、暗号形式、WS型等を直読した。外部公式資料の確認は主エージェントが行った。利用者の秘密ファイルは読んでいない。

| ID | 問い | 確認した事実 | 根拠 |
|---|---|---|---|
| F1 | Q1 | base/ebcdicは依存ゼロ、scsはその上、hostserver/tn5250/tn3270/vtは同位。デスクトップの外枠だけでは各機能を移植できない | 各 `packages/*/package.json`、`packages/tn5250/test/dependency-direction.test.ts` のLAYERS/SIBLINGS。採取結果は `docs/reference/migration-inventory.json` |
| F2 | Q1 | Vueと文字端末はTSの編集純関数を直接共有する | `packages/web-ui/src/components/ScreenGrid.vue:6`、`packages/terminal/src/app/editing.ts:2` |
| F3 | Q1 | 公開契約はHTTP/WS/MCPのwireだけでなくTS組込みAPIもある | `packages/server/src/index.ts` のSessionManager/buildApp/buildMcpServer/main、`packages/server/src/ws-messages.ts` のWsClientMessage/WsServerMessage |
| F4 | Q1 | CLI、端末、VS Code、HLLAPIは起動・接続経路が違う | `packages/cli/src/ts5250.ts`、`packages/terminal/src/transport/cli.ts`、`vscode-extension/src/serviceManager.ts`、`crates/hllapi/src/http.rs` |
| F5 | Q2 | 現Electronは外部Nodeを起動し、health確認後にNodeと同じHTTP originを表示する | `electron/main.cjs` のstartServer/waitForHealth/createWindow、`:167` のspawn、`:271` のloadURL |
| F6 | Q2 | WSはlocation.host依存、RESTは相対URL、pagehideのfallbackはBeacon | `packages/web-ui/src/ws-client.ts:20`、`components/PrinterPane.vue:240`、`session-controller.ts:1443` |
| F7 | Q3 | profiles/connections/.envと、localStorageのキー割当・外観・画面設定・テーマ・スキンは別の保存層 | `electron/main.cjs` のresolveDataDir/resolveProfiles、`packages/web-ui/src/stores/keybindings.ts:184`、appearance/viewSettings、composables/useTheme/useSkin |
| F8 | Q3 | Electronの引数にmacros指定が無く、サーバー既定はcwdのmacros.json | `electron/main.cjs` のstartServer、`packages/server/src/main.ts` のparseArgs。実際の利用者データ所在は未確認 |
| F9 | Q3 | 暗号形式はAES-256-GCM、鍵32bytes、IV12bytes、`v1:ivB64:tagB64:ctB64` | `packages/server/src/secret-crypto.ts` のVERSION/IV_LEN/KEY_LEN/encrypt/decrypt。移植時はダミー値で相互復号を確認可能 |
| F10 | Q3 | GUI終了時の子kill、ページのclose通知、NodeのSIGTERM処理は別経路 | `electron/main.cjs:286`、`packages/web-ui/src/session-controller.ts:1443`、`packages/server/src/main.ts:417`。クラッシュ時の残留は未実測 |
| F11 | Q4 | IMEはDOM値とselectionを直接変更し、合成確定を独自編集モデルへ戻す | `packages/web-ui/src/components/ScreenGrid.vue` のonCompositionStart/onCompositionEnd、`composables/useKeymap.ts` のIME除外 |
| F12 | Q4 | 印刷はblank popup/document.write/print、PDF保存はBlob/download。一方Electronはpopupをdenyする | `components/PrinterPane.vue` のprintReport/downloadPdf、`electron/main.cjs:231`。この組合せの実動作は未確認であり、現Electronを無条件の印刷正解にしない |
| F13 | Q4 | 既存IME実機スクリプトはChromium/CDPであり、そのままではWebKitのOS IME確認にならない | `scripts/verify-browser-dbcs.mjs` のchromium/Input.imeSetComposition、`packages/web-ui/test/ime-flow-next-field.test.ts` の合成イベント |
| F14 | Q4 | ホスト無しの起動確認とtrace再生の資産がある | `launcher/smoke.mjs`、`packages/tn5250/src/trace/replay.ts` のReplayTransport。再生は送信チャンクの厳密一致検証ではない |
| F15 | Q5 | 調査開始時はrustc/cargo/pkg-configとGTK/WebKitの開発用pcファイルが無かった。Ubuntu 24.04 x86_64、GUI用DISPLAYとWayland socket、WebKit共有ライブラリは存在した | 実行確認: `rustc --version`、`cargo --version`、`pkg-config --modversion webkit2gtk-4.1 gtk+-3.0`、`/etc/os-release`、共有ライブラリ/pcファイルの存在確認 |
| F16 | Q5 | Rustは公式rustupによりユーザー領域へ導入でき、導入後のrustc/cargoは1.100.0。sudoは非対話で失敗した | `sh.rustup.rs` の公式インストーラーをminimal/no-modify-pathで実行、`/home/asaomaro/.cargo/bin/{rustc,cargo} --version`、`sudo -n true` はpassword required |
| F17 | Q5 | ~~規定位置にACSアーカイブが無いので参照環境は未確認~~。後続調査でユーザー配置の `acs/IBMiAccess_v1r1.zip` から本体と入れ子emulator jarをscratchへ抽出・原典を開いた。.env.verifyの所在は未確認。秘密の.envは読んでいない | 移行先の `docs/reference/acs-reference.json` のfingerprintとD13,D15。元規定位置だけの探索結果をACSの不在判断に使わない |
| F18 | Q6 | TauriはWindowsでWebView2、macOS/LinuxでWebKitを使う | [Tauri WebView一覧](https://v2.tauri.app/reference/webview-versions/) |
| F19 | Q6 | Linuxの開発にはWebKitGTK等の開発パッケージが必要。WindowsはC++ Build Tools/WebView2、macOSはXcode系が必要 | [Tauri前提条件](https://v2.tauri.app/start/prerequisites/) |
| F20 | Q6 | sidecarはターゲット別の実行ファイルを同梱できる。Node実行ファイルを梱包してもJS実行時依存は別途必要 | [Tauri sidecar](https://v2.tauri.app/develop/sidecar/)、現行 `electron/scripts/prepare-app.mjs` |
| F21 | Q6 | Tauriのremoteコンテンツにnative APIを許すにはcapability設定が必要 | [Tauri capabilities / Remote API Access](https://v2.tauri.app/security/capabilities/#remote-api-access) |
| F22 | Q6 | 標準tauri-driverの直接利用はWindows/Linux。現在の公式案内ではWDIOのembedded方式はmacOSも対象で、別方式として有料のcross-platform forkもある | [Tauri WebDriver](https://v2.tauri.app/develop/tests/webdriver/)、Overview／Driving tauri-driver directly。実際の利用可能性は採用版と対象OSで未検証 |

外部資料の確認日は2026-11-14。依存・APIは実装時に採用版のソースと照合する。

訂正履歴: F22初稿の「macOSのデスクトップWebDriverは提供されない」という包括的な記述は、同資料のOverviewを開き直した結果、embedded方式の記載と矛盾したため撤回した。制約を標準tauri-driverの直接利用へ限定した。

## UIの規範と突き合わせ

既存Vueを維持し、新規の端末操作体系を作らない。以下は同一操作を各WebViewで再現できるかの確認観点であり、現時点の成功実績ではない。

| 規範／既存例 | 開く | 確定／取消 | キー | フォーカス |
|---|---|---|---|---|
| [WAI-ARIA APG modal dialog](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/) | トリガ操作 | Escで閉じる、完了は明示操作 | Tab/Shift+Tabは内部を巡回 | 開始時に内部へ、終了時は原則トリガへ戻す |
| 現行プリンターの印刷 | PrinterPaneの印刷ボタン | Webエンジンの印刷UIへ委譲 | OS/WebViewの印刷ダイアログに従う | printReportは開いたwindowへfocus。戻り先の実動作は未確認 |
| 現行ファイル／PDF保存 | UIの保存ボタン | Blob/download経路へ委譲。新しいネイティブ選択UIは未導入 | OS/WebViewの保存UIへ委譲 | エンジン側ダイアログの取消後に元ペインへ戻るか未確認 |

アプリ内モーダルへAPGの規範を採る。OS標準ダイアログをアプリ側で模倣せず、採用候補の実際の部品で確定・取消・フォーカスを測る。端末画面では既存キー割当を優先し、F5誤リロード防止等を解除しない（`composables/reloadGuard.ts`）。印刷popupと外部リンクは役割が異なるため、一律禁止／一律native権限付与は採らない。

## 影響範囲

- RustのGUI非依存コア／サーバー、WebView外枠、Nodeを残す比較期間のランチャー
- TSの公開パッケージ、Vue・文字端末の編集層、公開WS/REST/MCP/HLLAPI契約
- 配布物、Node同梱、データディレクトリ、暗号鍵、Web storage、終了管理
- 認可・設定管理と実機検証資産。移行元のファイルは変更しない

## 実現性 / リスク

- OS WebViewの仕組みとsidecarは公式に存在するが、ts5250での操作互換性はまだ確認していない
- 開発パッケージの導入は管理者権限が必要で、ユーザーへ非同期で導入可否を確認中。Rust単体のライブラリ／ランチャー開発は進められる
- ACSと実機識別子が無いため、5250プロトコルの移植を推測で始めない。GUI比較や公開契約の棚卸しとは分離し、必要になる前に配置場所を確認する
- Windows/macOSの実機は本環境では未確認。対応OSは現行の3系統を目標に保ち、Linuxの成功を他OSの対応完了と読み替えない
- Tauriの最小OS説明は将来の依存更新と別問題。製品の最低OS版は採用依存と対象実機で確定する

## 実装アンカー

- A1: Node起動引数とhealth応答 — `packages/server/src/main.ts` のparseArgs、`packages/server/src/app.ts:140`。Rustランチャーはここを変更せず起動する
- A2: Web画面配信／同一origin — `electron/main.cjs` のstartServer、`packages/web-ui/src/ws-client.ts:20`
- A3: 一時設定によるホスト不要smoke — `launcher/smoke.mjs` のrun/waitReady
- A4: 設定保存先・鍵・マクロ — `electron/main.cjs` のresolveDataDir、`packages/server/src/secret-crypto.ts`、`macro-store.ts`
- A5: 公開wire契約 — `packages/server/src/ws-messages.ts`、`app.ts`、`mcp-tools.ts`、`hllapi-routes.ts`
- A6: 編集・合成入力 — `packages/web-ui/src/components/ScreenGrid.vue` のonCompositionStart/onCompositionEnd、`packages/terminal/src/app/editing.ts`
- A7: 印刷／保存 — `packages/web-ui/src/components/PrinterPane.vue` のprintReport/downloadPdf
- A8: RustプロトコルのACS照合起点 — 未特定（規定位置にアーカイブ無し。配置場所の確認が必要）

## 実装時の注意

- 比較試作は空の専用データディレクトリで動かし、既存利用者設定・秘密を複写しない。profiles/connections/macrosをすべて明示する
- Nodeを残す段階でメモリ削減をRustサーバーの効果として記録しない。初期の約152 MiBは固定の必要量ではない
- 空きポートの探索とbindの間には競合がある。既存の別サーバーのhealthだけを見て成功扱いにしない
- 子プロセスのエラー出力に秘密が無いと断定しない。生ログはgitignore対象の専用データに保存し、ログ全体をエラー文字列へ複写しない
- TS library APIとwire互換は別。Rust実行ファイルの成功だけでTSライブラリを削除しない

## design への申し送り

- まずGUI非依存のランチャーと隔離データによる比較基盤を作り、Tauri候補はNodeと同じHTTP originを開く。既存UIにnative shell等を公開しない
- Rust移植は既存の層境界を保つ。TS編集層を残す段階ではAPI型と編集コードを撤去しない
- 採用閾値は設計時に自律判断として記録する。最初は退行を検出する基準とし、実測が無い削減率を約束しない
- 管理者パッケージ、ACS配置、実機接続識別子、OS別検証の未確定を継続管理する。これらを未検証のまま製品化や全面移行完了とは扱わない
