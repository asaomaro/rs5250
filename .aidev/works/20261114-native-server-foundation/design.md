# 仕様: RustサーバーとTauriの共通起動

## 概要
新規 `ts5250-server` crateのlibraryをstandalone binaryとTauriが共有する。Nodeサイドカーは製品の依存から除き、同一プロセスのHTTPサーバーを所有する。最初の移植範囲は空ランチャーの読取だけである。

## 設計方針
- Axum/Tokioを利用し、HTTPと将来のWS・認証をapp層に集約する。プロトコルcrateの同位性は親architectureを維持する
- スタンドアロンは専用binary、Tauriはlibrary呼出しとする。Rust子プロセス案は不要なIPC・親死亡時の孤児管理を増やすため採らない
- 静的資産は起動時snapshotとし、許可ファイルだけを合計64MiB以下・最大4096ファイル・深さ16まで読み込む。全symlinkと特殊ファイルを拒否し、HTTP要求でディスクへアクセスしない。動的ServeDirはsymlink／変更時の境界が増えるためこの段階では使わない
- architecture工程は今回省略する。親workに層構造があり、今回の追加はserver app層と既存desktopの接続に限定される。プロトコル実装・永続化・認証の構造変更は扱わない

## 対象範囲
- Cargo.toml/Cargo.lock、`crates/server/{Cargo.toml,src/*.rs,tests/*.rs}`
- `crates/desktop/{Cargo.toml,src/main.rs,src/policy.rs}`
- Node無しの `scripts/native-smoke.py`、README、AGENTS、aidev smoke設定
- 旧比較ランチャーと測定器はreference用のまま残し、default-membersと製品の依存経路から外す
- 具体的には `reference/node-prototype/` の独立workspaceへ旧比較crate・旧Tauri・旧smoke/試験を隔離する。製品workspaceのcargo testがNodeを呼ばないようにし、過去の比較を再確認する場合だけ明示的に参照する

## 依拠する既存の事実
- 初期3API、editable、loaded条件はresearch F1–F3の `../ts5250/packages/web-ui/src/stores/{auth,systems}.ts` と `server/src/{app,config-routes}.ts` で確認済み
- 入口HTMLのno-cache、API404の優先はresearch F4の `server/src/app.ts:347,380`
- desktopのworker/終了・origin制限は `crates/desktop/src/main.rs::{start_worker,Session::stop,run}` と `policy.rs::allowed`（research F6）
- Axum/Tokioのlistenerとshutdown APIはresearch F7,F8の公式API資料。バージョンをCargo.lockへ固定する
- Vueの空状態要素は `../ts5250/packages/web-ui/src/components/LauncherPane.vue:155` の `.launcher .empty`

## インターフェース / データ構造
- `ServerOptions { web_root: PathBuf, port: u16 }`。port既定0、待受けは127.0.0.1固定。web_rootは必須で既存distを明示指定する
- `RunningServer::start(&ServerOptions) -> Result<Self, ServerError>`。静的資産を検証し、std listenerをbind、nonblocking化、専用Tokio runtimeを構成しserveをspawnする。listenerから確定URLを返すためログparseやport探索は不要
- `url(&self) -> &str`、`is_finished(&self) -> bool`、`shutdown(&mut self)`。停止signalはoneshot、task完了待ちは2秒、残存async taskはabortしてruntimeを停止する。Dropも停止し、shutdownは冪等
- 起動CLI: `ts5250-server --web-root <dist> [--port <0..65535>]`。desktopは同引数に `--smoke-test` / `--smoke-close` を追加。重複・未知引数・値不足・非UTF8ポートはエラー。helpは共通parserと別で各binaryが表示する
- 診断はstderr。smoke時の固定JSONイベントは既存GUI probe形式を使用。standaloneはstderrへ確定listen URLを通知する

### 読取API
| GET | 応答 |
|---|---|
| /healthz | `{ "status":"ok", "sessions":0 }` |
| /api/me | `{ "enabled":false }` |
| /api/systems | `{ "systems":[], "editable":false }` |
| /api/sessions-config | `{ "sessions":[], "editable":false }` |
| /api/version | `{ "name":"as400-5250", "version":<crate version> }` |

上記の別メソッドと未対応API／WS／MCPはJSON501。未知 `/api/*` はJSON404とする。ただし段階移植中の既存パス全列挙はしないため、既知の設定書込と `/ws` `/mcp` のみ明示501、他は404で未対応を示す。HEADはGETのheaderと空bodyを返す。

### 静的資産
- rootのindex.html（必須）、embed.html、favicon.ico/svg、apple-touch-icon.png と assets/ 配下の非hidden通常ファイルのみsnapshotへ入れる。許可root以外を探索しない
- index.htmlはUTF8かつVue root要素を含むことを確認。JS/CSS/画像/fontのMIMEを拡張子で決め、HTMLはno-cache、全応答にnosniff
- GET/HEAD `/` はindex.html、その他はsnapshotの完全一致のみ。SPA履歴URLのfallbackは未実装として404にする。未知assetsをHTML200へ変えない
- URI pathはpercent decodeしてUTF8検証、dot segment/backslash/NUL/二重slashを拒否。encoded slashも拒否して別表現へ正規化しない。拒否は400、未存在404、静的資産への書込405
- Assetsはローカル指定の信頼された配布物だけ。設定やユーザーファイルの配信用APIとして再利用しない

## 振る舞いの詳細
```mermaid
sequenceDiagram
  participant W as Tauri window
  participant B as 起動worker
  participant S as Rust server library
  W->>B: 状況画面を開いて起動
  B->>S: snapshot検証・bind・serve
  S-->>B: 所有URL
  B->>W: main threadでnavigate
  W->>S: Vue assets / 初期3API
  W->>B: close / exit
  B->>S: shutdown・期限付き待機
```
- 起動workerは開始前とstart後にstoppedを確認する。起動中のexitはworker join後に再度serverを停止する既存の二段停止を維持する
- サーバーtaskが意図せず終了したら状況画面へ戻り、固定日本語メッセージを表示する。pidは同一プロセスなので監視／kill対象にしない
- WebViewはincognito・能力なし・origin制限を維持する。新しいUI入力やキー処理を加えない
- smoke probeは `.launcher .empty` の可視性と初期3APIのstatus/bodyを確認してからwebview-readyを通知する。タイトルへ生レスポンスを流さず固定booleanだけ出す

## ドメイン固有の考慮
- ホスト接続は実装しない。ACS原典／実機で確定する必要のある挙動を仮実装で埋めない
- auth/storeを受理するCLIを用意しない。設定CRUDの501は信頼設定の受理拒否でもある。将来認証・所有・信頼の3層を設計してから有効化する
- Node不要の意味は新しいbinaryの起動依存を排除すること。ブラウザーJSはOS WebViewで動く。Vueビルドの置換はユーザー回答により別途計画する

## エラー処理 / 異常系
- web_root不足・資産不正・読込上限・bind失敗・runtime生成失敗は、秘密やパスを含めない固定ServerErrorへ分類する
- GUIは既存show_statusで表示し、終了操作を妨げない。引数エラーはウィンドウ生成前に非0終了する
- HTTPは詳細なfilesystemエラーや受信bodyをechoしない。未対応は固定の日本語errorとcodeを返す
- 起動後にstaticが書き換わってもsnapshotは不変。更新時は再起動を要する

## 受け入れ基準との対応
- AC1: 引数で指定したdistとNodeを呼べないテストPATHからstandaloneを起動し、実HTTPを検証してSIGTERMで終了する
- AC2: 同じdist/PATHでTauriを起動し、既存空状態と3API成功をDOM probeで確認、window.closeとSIGTERMでURLへ再接続できないことを確認する
- AC3: テスト生成の不足root・占有listenerでstart失敗を検証。native GUIには不足rootを渡しstatus-visibleと終了可能性を確認する
- AC4: research F1–F4から採った期待JSONと合成URI/POST/WS要求を実HTTPへ送り、shape/status/MIMEとroot外ファイル非露出を確認する
- AC5: Rust fmt/clippy/test、native-smoke、READMEの新コマンドを検証する。旧比較はreference表示としNodeを製品dependencyから外す
- AC-I1: native smokeが起動画面→空状態→window.closeと不足root時のstatus表示を観測する
- AC-I2: Rustでshutdown冪等・drop時のport閉鎖と起動直後終了を検証し、GUIのclose中起動でも残存HTTPが無いことを確かめる
- AC-I3: Tauri既存のcloseを利用しキー処理を追加しない。OSキー実操作の追加互換は未確認として親workへ残す
- AC-I4: 新たなfocusコードを足さず既存Vueのmountに委ねる。差分レビューで確認する
- AC-I5: キー／ホイールhandlerの追加が無いことを差分レビューする
