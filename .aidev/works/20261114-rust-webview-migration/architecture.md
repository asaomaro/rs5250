# 設計: GUI非依存コアと段階移行の境界

> 方針更新（2026-11-14、D14）: Tauri採用とNode.js排除はユーザー指示で確定。旧Nodeサイドカーと採否ゲートの記述は比較時の履歴であり、メモリ結果で後続移植を停止する判断は撤回した。Rustサーバー優先の現在作業は `20261114-native-server-foundation`。


## アーキテクチャ概要

```mermaid
flowchart TB
  probe[比較CLI Rust] --> runtime[desktop-runtime Rust]
  desktop[Tauri候補 Rust / 後続] --> runtime
  runtime --> shim[Node起動bootstrap]
  shim --> node[現行Nodeサーバー]
  desktop --> web[既存VueとTS編集層]
  web -->|同一origin HTTP / WS| node
  future[独立Rustサーバー / 後続] --> core[Rustコア群 / 後続]
  web -.互換契約で段階切替.-> future
```

破線および「後続」は未実装の計画。比較CLIの成功はTauriやRustサーバーの完成を意味しない。Nodeの所有者はruntimeだけとし、GUI／CLIが別々のspawn実装を持たない。

## コンポーネント / モジュール

- `crates/desktop-runtime`: LaunchOptionsの検証、新規データ領域、所有する子とそのログ、ready検証、終了とreap。GUIに依存しない
- `crates/desktop-probe`: CLI解析、終了シグナル、ready JSON、runtimeの呼び出し。独自HTTPサーバーや端末処理を持たない
- `scripts/node-sidecar.mjs`: 指定された既存mainをimportして引数を渡す。stdin EOFで終了する。API／設定／プロトコルを再実装しない
- `scripts/smoke.py` と `tests/`: バイナリ実体の起動・HTTP応答・正常終了・親／子異常終了・データ隔離を検証する。Node fixtureと移行元本体の検証は結果を分ける
- `crates/desktop`（後続）: WebViewとウィンドウ、起動エラー表示、外部リンク／印刷windowの分岐、終了イベント。native APIは必要になるまで公開しない
- `contracts/`（後続）: HTTP/WS/MCP/HLLAPIの言語非依存スキーマと合成fixture。TS利用側とRust利用側を同じ契約へ対応させる
- Rustコア群（後続）: base/ebcdic/scsと同位のhostserver/tn5250/tn3270/vt、上位のserver。相互依存の禁止は移行元の層制約を維持する

## インターフェース / データモデル

runtimeへ渡すのはsource path、data path、Node path、bootstrap path、起動timeoutだけ。接続先や資格情報を引数へ増やさない。最初は空のプロファイルだけを持つ比較用に限定する。

起動結果は所有する子のPIDとloopback URL。Nodeログはprivate領域に保存し、他の層は直接解析しない。port取得とhealthの検証はruntimeの内部に閉じる。Node側のログ形式が変わったら統合テストが失敗し、未知形式を推測で受けない。

spawn後はready以前もruntimeが子をRAIIで所有する。起動timeout、readyログ不正、health/root検証失敗、呼出しの途中エラーでは、子へ終了要求→期限後kill→waitを行ってから分類済みのLaunchErrorを返す。呼出元が成功時のRunningServerを受け取れなかった場合にも、子の所有責務が失われないことを統合テストで検証する。

公開wireの将来契約ではoptionalの省略とfalse/nullを区別する。TSからの組込みAPIはwireと別の互換層で扱い、Rustバイナリへ置換しただけでAPI互換としない（research F3）。

## 処理フロー / シーケンス

```mermaid
sequenceDiagram
  participant C as CLI / GUI
  participant R as runtime
  participant N as Node bootstrap + main
  C->>R: start(options)
  R->>R: 新規データ領域とprivateログを作成
  R->>N: spawn(stdin pipe / port 0 / loopback)
  N-->>R: 所有ログへlisten完了JSON
  R->>N: GET healthz / GET root
  N-->>R: health JSON / Web UI
  R-->>C: owned PID / URL
  C->>R: shutdown
  R->>N: SIGTERM（Unix）/ terminate（Windows比較段階）
  R->>R: wait / 必要ならkill + wait
```

親クラッシュ時はstdin pipeのEOFでNが終了する。正常終了の機会を与えるUnixと、Windowsの強制終了は比較段階の差として明記する。製品版のホスト接続中の終了保証は別の実機検証が必要。

## 設計判断

- GUI／サーバー一体型を採らない。独立サーバーとMCP stdioを維持するため
- 比較時は既存NodeのHTTP originを保持する。通信とWeb storageを同時に変えて比較条件を増やさないため
- sidecarのportは0でbindし、自分の子のlisten完了ログから取得する（decisions D6）。空きport探索はしない
- runtimeの環境変数継承はOS／実行に必要な最小限へ絞る。NodeのNODE_OPTIONS、AS400/PUB400等の設定を偶然継承して実機へ接続しない
- bootstrapの寿命パイプで親死活を監視する。TSサーバーの内部構造やI/Oをmonkey patchしない
- Cargoの初期workspaceはGUI非依存2crateのみ。GUI crateはGTK/WebKit依存の準備後に追加し、ビルド不能なGUIを検証済みとしない

## tasks への申し送り

最初はworkspace→runtime→CLI／実起動試験。GUI以降は開発依存が揃ってから進む。プロトコルはACS原典と実機測定の入口を確保してから着手する。

個々の移植領域は独立して検証・着地できるため、巨大なsubtask家族へまとめない。現workは移行全体の進捗を保持し、後続で別workへ切り出した場合は根拠と依存を同期する。未完了の領域をplaceholderコードで満たした扱いにしない。
