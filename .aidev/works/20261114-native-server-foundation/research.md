# 調査: Rustサーバーの最初の置換境界

## 調査の問い
- Q1: 既存Vueの空ランチャーが要求するAPIと成功条件は何か
- Q2: 起動・配信・終了をNode無しで所有できるか
- Q3: UIとセキュリティの既存境界をどう維持するか

## 判明した事実
- F1: 初回の認証確認は `../ts5250/packages/web-ui/src/App.vue:270` → `stores/auth.ts:17` のGET `/api/me`。無認証応答は `{enabled:false}`（`packages/server/src/app.ts:130`）。取得失敗でもUIが無認証扱いになるため、描画だけでは成功を確認できない
- F2: `LauncherPane.vue:40` → `stores/systems.ts:223` で `/api/systems` と `/api/sessions-config` を並列取得する。応答はそれぞれ `{systems:[],editable:false}` と `{sessions:[],editable:false}` が非永続の空設定に対応する（`server/src/config-routes.ts:239,290`、`app.ts:163`）。保存可能な設定ストアが無ければeditableはfalseである
- F3: `.launcher` はAPI失敗時にも存在する。`systems.ts:229` の非2xxではloadedをtrueにしない。`LauncherPane.vue:155` の空状態説明はloaded後にだけ出る。DOMとHTTPの両方を検証する必要がある
- F4: 未知APIはJSON404で静的SPAへ流さない（`server/src/app.ts:347`）。入口HTMLはno-cache（同:380）。無認証の既定待受けは127.0.0.1（`bind-host.ts:30`）
- F5: 空起動にはWebSocket、マクロ、プリンター一覧は不要。MacroMenuは端末paneのときだけmount（`App.vue:350`）。接続WSは `session-controller.ts:453` 等の操作時である。未移植経路を成功応答で埋める必要は無い
- F6: 既存Tauriは `crates/desktop/src/main.rs` のSessionがRunningServerを所有し、worker起動・main threadへのnavigate・RunEvent::Exitの停止とjoinを行う。`policy.rs::allowed` は内蔵画面と所有originへ遷移を制限する。Node固有箇所はLaunchOptions、引数parser、pid、try_waitである
- F7: Axumの公式資料で0.8.9、Tokioで1.54.1を確認した。AxumはTokio listener上のHTTP配信と停止futureによるgraceful shutdownを提供する。参照: https://docs.rs/axum/0.8.9/axum/ 、https://docs.rs/axum/0.8.9/axum/serve/struct.WithGracefulShutdown.html
- F8: Tokio runtimeはIO/timeを有効に構成でき、停止時間上限を設定できる。ただしblocking taskは停止時間を超えて生存し得る。参照: https://docs.rs/tokio/1.54.1/tokio/runtime/struct.Builder.html 、https://docs.rs/tokio/1.54.1/tokio/runtime/struct.Runtime.html#method.shutdown_timeout
- F9: tower-http ServeDirの公式説明では `..` とbackslash、存在しないファイルを404にする。symlinkによるroot外アクセス防止はこの説明には保証されていない。参照: https://docs.rs/tower-http/0.7.1/tower_http/services/struct.ServeDir.html 。採用する場合も境界の追加検証が必要
- F10: 新しいUI部品は作らず、既存状況画面とVueを継続利用する。既存状況画面の閉じる動作・描画検証は親workの `progress.md` / `review.md` のT4実測記録にある。印刷・OS IME・他OSは未確認のまま

## 影響範囲
- Cargo workspaceにRustサーバーlibrary/binaryを追加し、desktopの依存と引数を差替える
- 新しいnative smokeとREADMEを追加する。旧Node比較コードは製品依存から外し、比較資料と区別する
- 既存Vueのソース、プロトコル、ユーザーデータは変更しない

## 実現性 / リスク
- 既存distを入力に使えばNodeを起動せずHTTP配信・native描画が可能。ソースからVueを再ビルドする工程のNode排除は別途未確定
- 空設定の読取のみを正確に返す範囲である。追加ボタンはeditable=falseでも表示される（LauncherPane.vue:152）。書込APIは未対応として失敗させ、端末製品として完成したと扱わない
- 大きな静的資産の読込、停止中のHTTP接続、ポート競合、symlinkやencoded traversalを試験する必要がある

## 実装アンカー
- A1: `crates/desktop/src/main.rs::start_worker` / `Session::stop` — runtime差替えと同一プロセスサーバー所有
- A2: `crates/desktop/src/policy.rs::allowed` — origin制限を維持
- A3: `../ts5250/packages/server/src/app.ts:130` と `config-routes.ts:239,290` — 応答形状の原典
- A4: `../ts5250/packages/web-ui/src/components/LauncherPane.vue:155` — 読込完了後の空状態
- A5: Rustサーバーは新規 `crates/server`。既存Rustプロトコル実装は無く、将来移植の起点は親workで別途原典確認する

## 実装時の注意
- stderrの診断に秘密を載せない。サーバーは設定をまだ受理しないため、認証／所有／信頼設定の実装を省略した製品版として公開しない
- static入力に.envやroot外symlinkを混ぜない。停止時にHTTPのkeepalive待ちでGUI終了が無期限に延びないようにする
- NodeのPIDを所有するモデルから同一プロセス内のruntime/taskへ置き換える。旧GUI試験でbackend PIDをkillする手順は再使用しない

## design への申し送り
- 第一案: Axum/TokioのRust server crateを単独CLIとTauriで共有する。プロトコルcrateとは同位ではなく、将来それらを組み立てるapp層とする
- staticは起動時に許可資産だけをbounded snapshotへ読み込む構成を検討する。HTTP中に任意ファイルを開かず、symlinkを拒否すれば配信境界を小さくできる
- GUI probeはlauncherに加えて空状態の表示、初期3API成功を確認する
- 実機接続はこのwork対象外。ACS原典はscratchに準備済みだが、実機の識別子ファイルは未確認である
