# Research — `20261212-native-mcp-stdio`

## 既存資産の確認（事実）
1. **共通 MCP JSON-RPC 2.0 エンジン (`crates/server/src/application/mcp/{mod.rs,protocol.rs}`)**:
   - `protocol::parse_request(bytes: &[u8]) -> Result<RpcRequest, RpcResponse>` が既に厳格な JSON-RPC 2.0 検証（バッチ配列・非オブジェクト・`jsonrpc != "2.0"`・`"id": null`・不明トップレベルキー・空 `method` の拒否、`serde_json::from_slice` による不正 UTF-8 / 不正 JSON の `-32700` 変換）を実装済み。
   - `mcp::dispatch(api: &Api, principal: &Principal, rpc: RpcRequest) -> DispatchOutcome` が `pub(crate)` で公開済み。
     - `DispatchOutcome::NotificationAccepted`: `id` 省略の通知（`notifications/initialized` 等）。
     - `DispatchOutcome::Revoked`: 資格失効（`Authority::local()` では通常発生しないが、防御的にループ終了して後始末する）。
     - `DispatchOutcome::Reply(RpcResponse)`: JSON-RPC 応答。
   - 13 ツール（`settings_list_configuration`, `terminal_{connect,list,snapshot,input,disconnect}`, `host_{attributes,signon_verify,command,list_objects,sql_query,ifs_list,ifs_read}`）は既存の `application::{settings, terminals, host}` に直接インプロセス委譲され、5250 秘匿欄マスク・TLS fail-closed・資格情報 zeroize・操作キャンセルを共有する。
2. **ローカル権限とサーバー初期化 (`crates/server/src/lib.rs`, `crates/server/src/authority/mod.rs`)**:
   - `Authority::local()` でローカル単一所有者の `Authority` を構築でき、`authority.local_principal()` が `Option<Principal>` を返す。
   - `open_settings(root, Authentication::Local)` と `open_host_trust(path)` が `crates/server/src/lib.rs` に既に存在し、`TS5250_STATE_KEY` 読み込みと DER 64 KiB 上限検証を行う。
   - `Api::new("127.0.0.1:0".parse().unwrap(), authority, writes, settings_api)` は HTTP リスナーを一切 bind せず、`Api::shutdown().await` がアクティブな全端末セッション（`Terminals::shutdown`）と全ホストサービス接続（`host::Registry::shutdown`）を停止する。
   - `Writes::close()` + `Writes::wait()` で受け付け済みディスク書込の完了を待ち、最後に `SettingsStore` をドロップすることで `settings.lock` が確実に解放される。
3. **CLI サブコマンド構造 (`crates/server/src/main.rs`)**:
   - `account-init` が `input.first().is_some_and(|arg| arg == "account-init")` で分岐する既存パターンを採用している。
   - `ctrlc::set_handler` が既に依存関係に入っており、`SIGINT` / `SIGTERM` を `AtomicBool` で受信できる。
4. **stdio 読取の注意点**:
   - `tokio::io::stdin()` は内部で `spawn_blocking` を使うが、プロセス終了時にブロッキング `read` スレッドが残っても問題なく終了できる設計にするため、専用 `std::thread::Builder` の `stdin` リーダから bounded `tokio::sync::mpsc::channel(16)` へ送信し、`BufRead::fill_buf` でバイト単位の 64 KiB 上限行読取を実装するのが最も決定論的でテストもしやすい（任意の `io::BufRead` / `io::Write` を受け取る純粋関数に分離して単体テスト可能）。
   - `SIGPIPE` 対策: Linux では親が `stdout` パイプを閉じた後に `stdout.write_all` すると、Rust バイナリはデフォルトで `SIGPIPE` を無視し `io::ErrorKind::BrokenPipe` を返すため、`BrokenPipe` を明示的に捕捉すればパニックせず安全に `Api::shutdown()` と `settings.lock` 解放を完遂できる。
