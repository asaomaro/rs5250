# Design — `20261212-native-mcp-stdio`

## 1. モジュール構成と責務
- **`crates/server/src/mcp_stdio.rs` (新規)**:
  - `McpStdioOptions`: `{ state_dir: Option<PathBuf>, host_ca_der: Option<PathBuf> }`。
  - `McpStdioArgs`: `Help` | `Run(McpStdioOptions)`。
  - `McpStdioArgError`: 引数パースエラー（未知オプション・値欠落・重複指定・空パス・余分な位置引数）。固定メッセージのみを `Display` し、生引数をそのままログ汚染しない。
  - `pub fn parse_args(input: &[OsString]) -> Result<McpStdioArgs, McpStdioArgError>`:
    - `input` が `["--help"]` または `["-h"]` のとき `Ok(McpStdioArgs::Help)`。
    - `--state-dir <directory>`（任意・最大 1 回・空文字列不可）、`--host-ca-der <file>`（任意・最大 1 回・空文字列不可）を受け付ける。
    - それ以外は `Err(McpStdioArgError)`。
  - `pub fn run_stdio(options: &McpStdioOptions, stopped: Arc<AtomicBool>, notify: Arc<Notify>) -> Result<(), McpStdioError>`:
    - `stopped.load(Ordering::SeqCst)` がすでに `true` なら即 `Ok(())`。
    - `open_host_trust`（`--host-ca-der` 指定時）と `open_settings(root, Authentication::Local)`（`--state-dir` 指定時）で検証・初期化。HTTP リスナーは一切生成しない。
    - `Authority::local()` と `authority.local_principal()` を取得。
    - `SettingsApi` は `settings` が `Some` のときのみ構築（`None` のときは `settings_api = None`、`--host-ca-der` だけ指定された場合も `open_host_trust` 検証自体は起動時に失敗検出する）。
    - 専用 Tokio multi-thread runtime（worker_threads(2), enable_io, enable_time）を作成し、`Api::new("127.0.0.1:0".parse().unwrap(), authority, writes.clone(), settings_api)` を構築。
    - `stdin` 読取スレッド（`ts5250-mcp-stdin`）を起動し、bounded `tokio::sync::mpsc::channel::<StdinFrame>(16)` へ `read_bounded_line` の結果を送る。`ReadError` を送った直後、および `tx.blocking_send(...)` が `Err`（受信側クローズ）を返した場合は即座にスレッドのループを抜ける。
    - `runtime.block_on(serve_loop(&api, &principal, rx, &mut io::stdout().lock(), &stopped, &notify))` を実行。
    - `serve_loop` 終了後（正常 EOF / シグナル中断 / `BrokenPipe` / I/O 異常 / `Revoked` いずれでも）必ず以下の順で後始末する:
      1. `writes.close()`（新規書込受付停止）
      2. `runtime.block_on(tokio::time::timeout(Duration::from_secs(2), api.shutdown()))`（端末・ホストソケットを上限 2 秒で停止）
      3. `drop(api)` および `drop(principal)`（`SettingsStore` 参照を解放）
      4. `runtime.shutdown_timeout(Duration::from_millis(100))`
      5. `writes.wait()`（受付済みディスク書込の完了待機）
      6. `drop(settings)`（`settings.lock` の確実な解放）
- **`crates/server/src/application/mod.rs` (小変更)**:
  - `mod mcp;` を `pub(crate) mod mcp;` にし、`mcp_stdio` から `application::mcp::{dispatch, protocol}` を直接利用する。
- **`crates/server/src/lib.rs` (小変更)**:
  - `pub mod mcp_stdio;` を追加。
  - `open_settings` と `open_host_trust` を `pub(crate)` にして `mcp_stdio` から共有する。
- **`crates/server/src/main.rs` (小変更)**:
  - `input.first().is_some_and(|arg| arg == "mcp-stdio")` で `mcp_stdio_main(&input[1..])` へ分岐。
  - `--help` / `-h` に `ts5250-server mcp-stdio [--state-dir <directory>] [--host-ca-der <file>]` を追加（`stderr` 出力のみ）。
  - `mcp_stdio_main`:
    - `mcp_stdio::parse_args(input)` を呼び、`Help` なら使い方を `stderr` へ出して `ExitCode::SUCCESS`、引数エラーなら `stderr` へ出して `ExitCode::from(2)`。
    - `stopped = Arc::new(AtomicBool::new(false))` と `notify = Arc::new(Notify::new())` を作り、`ctrlc::set_handler` で `stopped.store(true, Ordering::SeqCst); notify.notify_waiters();` を登録する。`ctrlc::set_handler` が `Err(_)` を返した場合は `main.rs` と同様に固定メッセージを `stderr` のみへ出力し `ExitCode::FAILURE` を返す（`stdout` は空のまま）。
    - `mcp_stdio::run_stdio(&options, stopped, notify)` を呼び、`Ok(())` なら `ExitCode::SUCCESS`、`Err(error)` なら固定分類エラーを `stderr` へ出して `ExitCode::FAILURE`（`stdout` には一切書かない）。

## 2. 有界バイト行リーダ (`read_bounded_line`)
`const MAX_MCP_STDIO_LINE: usize = 64 * 1024;`（HTTP の `MAX_MCP_BODY` と一致。末尾 `\r\n` / `\n` を除くペイロード上限）。

```rust
enum StdinFrame {
    Line(Vec<u8>),
    Oversized,
    ReadError,
}
```

- `read_bounded_line<R: BufRead>(reader: &mut R, limit: usize) -> Option<StdinFrame>`:
  - `reader.fill_buf()` をループで読み取る。`ErrorKind::Interrupted` は継続再試行、その他の `io::Error` は `Some(StdinFrame::ReadError)`。
  - `buf.is_empty()`（EOF）時:
    - `oversized` が立っていれば `Some(StdinFrame::Oversized)`。
    - 蓄積バイト `line` が空なら `None`（EOF 終了）。
    - EOF 時は `\r\n` 終端が存在しないため末尾 `\r` は剥がさず、`line.len() > limit` なら `Some(StdinFrame::Oversized)`。
    - 空白のみ（ASCII 空白 `b' ' | b'\t' | b'\r'` のみ）なら `None`、そうでなければ `Some(StdinFrame::Line(line))`（改行なし最終行を処理）。
  - `buf` 内に `b'\n'` がある場合（位置 `pos`）:
    - `chunk = &buf[..pos]` を検査。
    - `!oversized` の場合:
      - `line.len() + chunk.len() <= limit + 1` なら `line.extend_from_slice(chunk)`（末尾 `\r` を 1 バイトだけ後で剥がすため `+ 1` を許容）。
      - 超える場合は `line.clear(); oversized = true;` を必ず設定する。
    - `reader.consume(pos + 1)`。
    - `oversized` なら `Some(StdinFrame::Oversized)`。
    - `\n` 終端のため末尾が `b'\r'` なら 1 バイト除去する。
    - 除去後に `line.len() > limit` なら `Some(StdinFrame::Oversized)`。
    - 空白のみなら `line.clear()` して次の行へ継続（空行スキップ）。
    - そうでなければ `Some(StdinFrame::Line(line))`。
  - `buf` 内に `b'\n'` がない場合:
    - まだ `oversized` でなければ、`line.len() + buf.len() <= limit + 1` の範囲なら `line.extend_from_slice(buf)`、超えるなら `line.clear(); oversized = true;`（以降のバイトは改行または EOF までメモリ蓄積せず破棄）。
    - `reader.consume(buf.len())`。

この構造により、100 MiB の改行なし入力や単一チャンクの巨大行が来てもヒープ確保は高々 `limit + 1` バイトに抑えられ、`limit + 1` バイトの EOF 終端行も正確に `Oversized` となり、次の `\n` で確実に復帰して後続行を正常に処理できる。

## 3. ディスパッチループ (`serve_loop`) と終了・シグナル制御
- リクエストは到着順に **1 件ずつ逐次処理** する。
- ループ先頭で `stopped.load(Ordering::SeqCst)` を確認し、立っていれば即 `Ok(())`。
- 次のフレーム待ち:
  ```rust
  let notified = notify.notified();
  tokio::pin!(notified);
  notified.as_mut().enable();
  if stopped.load(Ordering::SeqCst) {
      break;
  }
  let frame = tokio::select! {
      biased;
      _ = &mut notified => break,
      frame = rx.recv() => match frame {
          Some(frame) => frame,
          None => break, // stdin EOF: 先行フレームはすべて処理済み
      },
  };
  ```
- フレーム処理:
  - `StdinFrame::ReadError` → `Err(McpStdioError::StdinIo)` を返してループ終了（呼び出し元で必ず後始末を実行）。
  - `StdinFrame::Oversized` → `RpcResponse::error(Value::Null, ERR_INVALID_REQUEST, "Invalid Request")` を `write_reply` で出力し継続。
  - `StdinFrame::Line(bytes)`:
    - `protocol::parse_request(&bytes)` が `Err(err_reply)` なら `write_reply` で出力し継続（不正 UTF-8 も `serde_json::from_slice` により `-32700` になる）。
    - `Ok(rpc)` なら `dispatch(&api, &principal, rpc)` をシグナル中断可能に待機する:
      ```rust
      let notified = notify.notified();
      tokio::pin!(notified);
      notified.as_mut().enable();
      if stopped.load(Ordering::SeqCst) {
          break;
      }
      let outcome = tokio::select! {
          biased;
          _ = &mut notified => break,
          outcome = application::mcp::dispatch(api, principal, rpc) => outcome,
      };
      ```
    - `DispatchOutcome::NotificationAccepted` → `stdout` へ何も書かず継続。
    - `DispatchOutcome::Revoked` → ループ終了（`Ok(())`、後始末を実行）。
    - `DispatchOutcome::Reply(reply)` → `write_reply(writer, &reply)`。
- `write_reply(writer: &mut impl Write, reply: &RpcResponse) -> Result<(), StdoutError>`:
  - `serde_json::to_writer(&mut buf, reply)` + `buf.push(b'\n')`（単一行 JSON + `\n` を保証）。
  - `writer.write_all(&buf)` と `writer.flush()` を実行（`ErrorKind::Interrupted` は再試行）。
  - `ErrorKind::BrokenPipe` は `Err(StdoutError::BrokenPipe)` → `serve_loop` は `Ok(())` として正常終了扱い（全後始末を実行）。
  - その他の I/O エラーは `Err(StdoutError::Io)` → `McpStdioError::StdoutIo` として非 0 終了（全後始末を実行）。

## 4. `stdin` リーダスレッドの寿命
- 親プロセスが `SIGINT`/`SIGTERM` または `stdout` `BrokenPipe` で終了する際、`stdin` リーダスレッドがブロッキング `read` で待機中でも、`run_stdio` は `stdin` スレッドを `join` せずに（detached スレッドとして）`writes.close()` / `api.shutdown()` / `runtime.shutdown_timeout()` / `writes.wait()` / `SettingsStore` 解放を終えてプロセスを終了する。
- これにより、`stdin` パイプが閉じられないまま `SIGTERM` を受けた場合でもプロセスがハングせず即座に終了コード `0` で終了し、`settings.lock` も確実に解放される。

## 5. 検証計画 (AC1, AC2, AC3, AC4, AC5, AC6)
- AC1: `mcp_stdio::parse_args`・`main.rs` 分岐・`stderr` 専用エラー出力・HTTP 非待受け。
- AC2: `read_bounded_line`・`protocol::parse_request`・逐次 `serve_loop`・通知無出力。
- AC3: `application::mcp::dispatch` 経由の 5250 端末操作と秘匿欄マスク。
- AC4: `application::mcp::dispatch` 経由のホストサービス操作・TLS fail-closed・機密非露出。
- AC5: `stdin` EOF インバンド終了・`SIGINT`/`SIGTERM` 即時中断・`stdout` `BrokenPipe` 終了と資源解放。
- AC6: `crates/server/tests/mcp_stdio.rs` の Node なしサブプロセス結合試験と既存回帰確認。
- `crates/server/src/mcp_stdio.rs` 内ユニットテスト:
  - `parse_args` の正常系・`--help`・異常系（未知フラグ・値欠落・重複・空パス）。
  - `read_bounded_line` の CRLF / LF / 空行スキップ / `limit` ちょうど / `limit + 1` 超過後の次行復帰 / 単一 `fill_buf` チャンクでの `> limit + 1` + `\n` / `limit + 1` バイトの改行なし EOF / `limit` バイト + `\r` の改行なし EOF / `limit` バイト + `\r` + 非 `\n` + `\n` / 末尾改行なし正常 EOF / 不正 UTF-8 バイト列 / `Interrupted` 再試行。
- `crates/server/tests/mcp_stdio.rs` サブプロセス結合試験（Node を含まない `PATH` で `env!("CARGO_BIN_EXE_ts5250-server")` を実起動）:
  1. CLI エラー・`--help`・stdout 純粋性（`--help`・未知フラグ・不正 `--host-ca-der`・ロック競合 `--state-dir` がすべて `stdout` 空、`stderr` のみ出力、期待終了コード）。
  2. JSON-RPC 2.0 境界 & MCP ライフサイクル（パイプライン投入・空行・末尾改行なし最終行・不正 UTF-8 `-32700`・不正 JSON `-32700`・バッチ配列 / `"id": null` `-32600`・64 KiB 超行 `-32600` 後の次行正常復帰・未知メソッド `-32601`・未知ツール `-32602`・`initialize` / `notifications/initialized` 無出力 / `ping` / `tools/list` 13 ツール）。
  3. 端末操作エンドツーエンド（合成 TN5250 対向、`--state-dir` ありで `settings_list_configuration` → `terminal_connect` → `terminal_list` → `terminal_snapshot` 秘匿入力欄マスク検証 → `terminal_input` → `terminal_disconnect`、および `--state-dir` なしの安全失敗）。
  4. ホストサービス操作エンドツーエンド（合成 Hostserver 対向、`host_attributes` / `host_signon_verify` 拒否機密非露出 / `host_command` / `host_list_objects` / `host_sql_query` / `host_ifs_list` / `host_ifs_read` + TLS 未信頼 CA の fail-closed）。
  5. 終了と資源解放（`stdin` EOF / `SIGTERM` / `stdout` 閉鎖 `BrokenPipe` それぞれで、接続中端末・ホストソケットが切断され、`settings.lock` が解放されて別プロセスから同一 `--state-dir` を開けること、終了コード `0`）。
