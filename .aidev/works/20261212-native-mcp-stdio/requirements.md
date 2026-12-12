# Requirements — `20261212-native-mcp-stdio`

## Goal
`ts5250-server` にネイティブ MCP stdio エントリポイント（`ts5250-server mcp-stdio`）を追加し、MCP stdio クライアントから Node.js 依存なし・HTTP 待受けなしで 5250 端末操作および IBM i ホストサービス操作を実行・終了できる状態にする（移行受入経路 `T13.mcp-stdio`）。

## Scope
- `crates/server/src/main.rs` に `mcp-stdio` サブコマンド（`ts5250-server mcp-stdio [--state-dir <directory>] [--host-ca-der <file>]`）を追加し、`ts5250-server --help` にも記載する。
- `crates/server/src/mcp_stdio.rs`（および `crates/server/src/lib.rs` の公開エントリ）で stdio トランスポートを実装し、既存の `application::mcp::{protocol::parse_request, dispatch}` と `application::Api`（`Authority::local()` + 任意の `SettingsStore` / `HostTrust`）をインプロセス再利用する。
- 実バイナリ `ts5250-server mcp-stdio` を Node なし `PATH` で起動するサブプロセス結合試験 `crates/server/tests/mcp_stdio.rs` を追加する。

## Out of Scope
- 旧 Node.js 版 MCP stdio サーバーの CLI フラグ互換、旧設定形式の自動変換・初回移行処理。
- stdio 経由での HTTP サーバー同時起動や `--accounts` マルチユーザー認証モード（stdio は単一ローカルプロセス所有者前提の `Authority::local()` 境界）。
- MCP resources / prompts / SSE / サーバー主導サンプリング。
- 実 IBM i 実機への接続検証（本 work では固定対向合成 TN5250 / Hostserver で検証し、実機未確認である旨を証跡へ明記する）。

## Acceptance Criteria
- [ ] AC1: (CLI入口・stdoutプロトコル専用・HTTP非待受け)
  `ts5250-server mcp-stdio [--state-dir <directory>] [--host-ca-der <file>]` で起動でき、`--web-root` を要求せず HTTP リスナーを一切待受けない。`ts5250-server --help` に `mcp-stdio` を表示し、`ts5250-server mcp-stdio --help` / `-h` は使い方を `stderr` のみへ出力して `stdout` 空・終了コード `0` で終了する。`stdout` には改行区切り JSON-RPC 2.0 応答のみを出力し、起動失敗・引数エラー・診断ログはすべて `stderr` にのみ出力して `stdout` を汚染しない。不正引数・読込不能 `--host-ca-der`・不正またはロック競合中の `--state-dir` は `stdout` 空のまま非 0 終了する。
- [ ] AC2: (JSON-RPC 2.0 / MCP 2025-03-26 フレーミング・逐次実行・境界検証)
  `stdin` からバイト列として改行区切り（`\n` / `\r\n`）JSON-RPC 2.0 メッセージを受信順に 1 件ずつ逐次処理する。空行・空白のみの行は無視し、EOF 直前の改行なし非空最終行も処理・flush する。1 行のペイロード上限（末尾 `\r\n` / `\n` を除く）を `64 KiB` とし、上限超過行はメモリ無制限確保せずに改行または EOF まで破棄して `"id": null` の `-32600` (`Invalid Request`) を返し、後続の正常行を引き続き処理する。不正 UTF-8 バイト列や不正 JSON は生バイト列を `stderr` へ出さずに `"id": null` の `-32700` (`Parse error`) を返してセッションを継続する。バッチ配列・非オブジェクト・`"id": null`・不明トップレベルキーは `-32600`、未知メソッドは `-32601`、不正パラメータ・未知ツールは `-32602` を返す。`initialize` / `ping` / `tools/list`（13 ツール）が動作し、`notifications/initialized` 等の通知（`id` 省略）に対しては `stdout` へ何も出力しない。`DispatchOutcome::Revoked` が返った場合もパニックせず、安全にループを終了して後始末を行う。
- [ ] AC3: (端末操作と 5250 秘匿保護)
  既存の `application::mcp::dispatch` を通じて `settings_list_configuration` / `terminal_connect` / `terminal_list` / `terminal_snapshot` / `terminal_input` / `terminal_disconnect` を実行でき、合成 TN5250 対向で接続・画面取得・秘匿入力欄マスク維持・キー入力・切断が完結する。`--state-dir` 未指定時は保存済み設定を要求する操作が安全に失敗する。
- [ ] AC4: (ホストサービス操作・TLS fail-closed・機密非露出)
  `host_attributes` / `host_signon_verify` / `host_command` / `host_list_objects` / `host_sql_query` / `host_ifs_list` / `host_ifs_read` を既存ホスト基盤へ委譲して実行できる。`Security::Tls` で `--host-ca-der` 未設定または未信頼 CA の場合は平文フォールバックせず失敗（`CONFLICT` / 接続拒否）し、資格情報・拒否理由の機密本文を応答・`stderr` へ露出しない。
- [ ] AC5: (EOF / シグナル / I/O 異常時の安全な終了と資源解放)
  - `stdin` EOF 時は、EOF より前に受信した有効メッセージ（パイプライン投入および末尾改行なし最終行を含む）をすべて処理・flush してからインバンドでループを終了し、全後始末（`Api::shutdown()` による端末・ホストソケット停止、`Writes` 完了待機、`settings.lock` 解放）を終えて終了コード `0` で終了する。
  - `SIGINT` / `SIGTERM` 受信時は、進行中のディスパッチや待機を即座にアウトオブバンド中断し、同じ全後始末を終えて終了コード `0` で終了する。
  - `stdout` 書込／flush が `ErrorKind::BrokenPipe` で失敗した場合はパニックせず即座にループを終了し、全後始末を終えて終了コード `0` で終了する。それ以外の致命的 `stdout` / `stdin` I/O 異常（`ErrorKind::Interrupted` は再試行）では機密を含まない固定分類メッセージを `stderr` へ出し、全後始末を終えて非 0 で終了する。
- [ ] AC6: (Node なしサブプロセス結合検証と既存退行なし)
  Node を含まない `PATH` でコンパイル済み `ts5250-server mcp-stdio` バイナリを起動する `crates/server/tests/mcp_stdio.rs` が AC1〜AC5 を検証し、`cargo test -p ts5250-server --offline --locked` および `aidev smoke`（必要時は専用 Xvfb を使用し表示条件を記録）がすべて通る。
