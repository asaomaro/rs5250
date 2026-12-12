# Design — `20261212-native-cli-tui-linux`

## 1. モジュール構成と責務
- **`crates/server/src/tui.rs` (新規)**:
  - `TuiOptions`: `{ state_dir: PathBuf, session: Identifier, scope: TuiScope, host_ca_der: Option<PathBuf> }`（`TuiScope`: `Personal` 既定 / `Shared`）。
  - `TuiArgs`: `Help` | `Run(TuiOptions)`。
  - `TuiArgError`: 必須引数欠落（`--state-dir`, `--session`）・重複フラグ・空値・不正識別子・不正 `--scope`・未知オプションを固定日本語メッセージで返す（生引数をエコーしない）。
  - `pub fn parse_args(input: &[OsString]) -> Result<TuiArgs, TuiArgError>`。
  - `TuiError`: `Startup(ServerError)` | `Tty` | `ConnectFailed` | `SessionFailed` | `StdoutIo`。すべて固定日本語メッセージのみを表示。
  - `RawTermGuard` (`#[cfg(unix)]`):
    - `io::stdin().is_terminal()` が `false` なら `saved: None`（何もしない）。
    - `true` なら `/bin/stty -g`（`.stdin(Stdio::inherit())`）で元設定を取得し末尾改行を `trim()`（空なら `Err(TuiError::Tty)`）、続いて `/bin/stty raw -echo`（`.stdin(Stdio::inherit())`）を適用。失敗時は保存済み設定があれば即復元し `Err(TuiError::Tty)` を返す（fail-closed）。
    - `Drop` 時に `saved` があれば `/bin/stty <saved>`（`.stdin(Stdio::inherit())`）を実行し、`stdout` へ `\x1b[?25h\x1b[0m\r\n` を出力・flush する（`Drop` 内のエラーはパニックせず無視）。
  - `pub fn run_tui(options: &TuiOptions, stopped: Arc<AtomicBool>, notify: Arc<Notify>) -> Result<(), TuiError>`:
    1. `stopped.load(Ordering::SeqCst)` なら即 `Ok(())`。
    2. `open_host_trust`（`--host-ca-der` 指定時）と `open_settings(&options.state_dir, Authentication::Local)` を検証・オープン（HTTP リスナー非起動）。
    3. `Authority::local()`・`local_principal()`・`SettingsApi::new(store, host_trust)`・`Api::new("127.0.0.1:0".parse().unwrap(), authority, writes.clone(), Some(settings_api))` を構築。
    4. 専用 Tokio multi-thread runtime（worker_threads(2)）を作成し、以降の接続〜実行〜終了をすべて単一の後始末ブロックで包む（途中の失敗・タイムアウト・`TuiError::Tty` でも `?` で後始末を飛ばさない）。
    5. `call_start` で `{"session": options.session, "selection": {"scope": "personal"|"shared"}}` を開始。非 2xx（`NOT_FOUND` / `CONFLICT` / `BAD_REQUEST` 等）は `Err(TuiError::ConnectFailed)`。
    6. 初期接続完了（`state == "open"`、`failed`、または `closed`）をシグナル中断可能に待機（最大 15 秒）。`failed` またはタイムアウト時は `Err(TuiError::ConnectFailed)`、`closed` は `Ok(())`。
    7. `RawTermGuard::enter()` で TTY raw モードへ移行（非 TTY 時は no-op）。失敗時は即座に後始末へ進む。
    8. Detached `ts5250-tui-stdin` スレッドから `mpsc::channel::<StdinChunk>(32)` へ生バイトチャンクを送信。
    9. `serve_loop` で 50ms 間隔のスナップショット更新＋入力イベント処理＋シグナル中断（`notified().enable()` + `Ordering::SeqCst` + `tokio::select! { biased; }`）を実行。`state == "open"` で `view: null`（ネゴシエーション中）の間は描画・入力をスキップし、`call_input` の `409 Stale` は非致命として次ティックで再取得する。
    10. 終了時は成否にかかわらず必ず `call_disconnect`（ハンドルがある場合、上限 1 秒）→ `writes.close()` → `runtime.block_on(async { let _ = tokio::time::timeout(Duration::from_secs(2), api.shutdown()).await; })` → `drop(api)` → `drop(principal)` → `runtime.shutdown_timeout(Duration::from_millis(100))` → `writes.wait()` → `drop(settings)` → `drop(raw_guard)` の順で後始末する。
- **`crates/server/src/application/mod.rs`**: `mod terminals;` を `pub(crate) mod terminals;` に変更。
- **`crates/server/src/application/terminals.rs`**: `call_start` / `call_snapshot` / `call_input` / `call_disconnect` を `pub(crate)` に変更。
- **`crates/server/src/lib.rs`**: `pub mod tui;` を追加。
- **`crates/server/src/main.rs`**: `tui` サブコマンド分岐・`--help` 記載・`ctrlc::set_handler`（`Ordering::SeqCst` + `notify_waiters()`）を追加。

## 2. インクリメンタル入力パーサ (`KeyParser`)
`read()` 境界を跨ぐマルチバイト UTF-8 および ANSI CSI / SS3 エスケープシーケンスを安全に復元する純粋状態機械：
- 内部バッファ `buf: Vec<u8>`（上限 64 バイト、超過時は安全にリセット）と、未完了 `ESC` シーケンスの最終受信時刻 `esc_since: Option<Instant>` を保持。
- 返却イベント `TuiKey`:
  - `Quit`（`Ctrl+Q` `0x11` / `Ctrl+C` `0x03`）
  - `Enter`（`\r` / `\n`）
  - `Tab`（`\t`） / `BackTab`（`\x1b[Z`）
  - `Backspace`（`0x7f` / `0x08`）
  - `Delete`（`\x1b[3~`）
  - `Home`（`\x1b[H` / `\x1b[1~` / `\x1bOH`） / `End`（`\x1b[F` / `\x1b[4~` / `\x1bOF`）
  - `PageUp`（`\x1b[5~`） / `PageDown`（`\x1b[6~`）
  - `ArrowUp` (`\x1b[A`), `ArrowDown` (`\x1b[B`), `ArrowRight` (`\x1b[C`), `ArrowLeft` (`\x1b[D`)
  - `Function(u8)`（1..=12: `\x1bOP`..`\x1bOS` = F1..F4、`\x1b[11~`..`\x1b[15~` = F1..F5、`\x1b[17~`..`\x1b[21~` = F6..F10、`\x1b[23~` = F11、`\x1b[24~` = F12）
  - `Text(String)`（印字可能 UTF-8 文字を最大 64 文字 `MAX_TEXT_CHARS` ごとにチャンク化）
- 不完全な UTF-8 末尾（1〜3 バイト）や不完全なエスケープシーケンス（`\x1b`, `\x1b[`, `\x1b[1`, `\x1bO`）は次チャンク到着まで保持し、`esc_since.elapsed() >= 50ms` 経過した単独 `ESC` や未知シーケンス・不正 UTF-8 バイトはパニックせず安全に破棄する。

## 3. プロトコル別アクション変換 (`key_to_input_body`)
- プロトコル判定: `snapshot["protocol"]` が省略（`None`）または `"tn5250"` のとき **TN5250**、`"tn3270"` のとき **TN3270**、`"vt"` のとき **VT**。
- **TN5250**（トップレベル `"version": view["version"]`）:
  - `Text(s)` → `{"version": v, "action": {"type": "text", "text": s}}`
  - `Enter` → `{"type": "aid", "key": "Enter"}`
  - `Function(n)` → `{"type": "aid", "key": format!("F{n}")}`（`AidKey::parse` 準拠）
  - `PageUp` → `{"type": "aid", "key": "PageUp"}`, `PageDown` → `{"type": "aid", "key": "PageDown"}`
  - `Tab` → `{"type": "key", "key": "tab"}`, `BackTab` → `{"type": "key", "key": "back_tab"}`（`modifiers` なし）
  - `Backspace` → `"backspace"`, `Delete` → `"delete"`, `Home` → `"home"`, `End` → `"end"`, `ArrowUp` → `"up"`, `ArrowDown` → `"down"`, `ArrowLeft` → `"left"`, `ArrowRight` → `"right"`
- **TN3270**（トップレベル `"version": view["version"]`）:
  - `Text(s)` → `{"type": "text", "text": s}`, `Enter` → `{"type": "aid", "key": "Enter"}`, `Function(n)` → `{"type": "aid", "key": format!("F{n}")}`
  - `Tab` → `"tab"`, `BackTab` → `"back_tab"`, `Backspace` → `"backspace"`, `Delete` → `"delete"`, `Home` → `"home"`, `Arrow*` → `"up"|"down"|"left"|"right"`（未対応 `End`/`PageUp`/`PageDown` は `None` で安全無視）。
- **VT**（トップレベル `"version": view["input_version"]`）:
  - `Text(s)` → `{"version": iv, "action": {"type": "text", "text": s}}`
  - `Enter` → `"enter"`, `Tab` → `"tab"`, `BackTab` → `{"type": "key", "key": "tab", "modifiers": {"shift": true, "alt": false, "control": false}}`, `Backspace` → `"backspace"`, `Delete` → `"delete"`, `Home` → `"home"`, `End` → `"end"`, `PageUp` → `"page_up"`, `PageDown` → `"page_down"`, `Arrow*` → `"up"|"down"|"left"|"right"`, `Function(n)` → `format!("F{n}")`。

## 4. ANSI 画面レンダラ (`render_frame`)
- マスク済み `view`（`View` / `VersionedFrame` 共通 JSON）から `\x1b[H\x1b[2J` + 各行のセル文字（幅 `0` の継続セルはスキップ、`cell[0]` が `null` かつ幅 `w > 0` のときは `w` 個の空白を出力、制御文字は空白化、行区切りは raw TTY 向けに `\r\n`）+ 反転ステータス行（`[ts5250-tui] <session> | <protocol> | v<version> | (row,col) | Ctrl+Q: quit`）+ カーソル移動 `\x1b[row;colH`（`cols > 0` かつ `cursor: Some(idx)` 時のみ 1 始まり座標で出力）を構築し、`write_all` / `flush`（`Interrupted` 再試行、`BrokenPipe` は `Ok(())` 終了）。

## 5. AC 対応と検証計画
- AC1: `parse_args` 単体試験 + `crates/server/tests/tui.rs`（`--help`・引数異常・ロック競合・不在セッション・`WrongKind`・`--scope shared`）。
- AC2: `KeyParser`（読取境界分割・UTF-8・64 文字分割・全キー・単独 ESC 経過時間・不正バイト無視）・`key_to_input_body`（TN5250/TN3270/VT）・`render_frame`（`View`/`VersionedFrame`/`\r\n`）単体試験 + `crates/server/tests/tui.rs` 合成 TN5250 接続・画面描画・秘匿欄 (`0x27`) 非露出・キー入力 (`Enter` `0xF1`) 確認。
- AC3: `crates/server/tests/tui.rs` で TLS CA 未設定 fail-closed（非 0 終了＋`settings.lock` 解放）、ホスト切断（`state == "closed"` -> 終了 0）、到達不能（非 0 終了＋`settings.lock` 解放）。
- AC4: `crates/server/tests/tui.rs` で `Ctrl+Q`・`SIGTERM`・`stdin` EOF・`stdout` `BrokenPipe`・実 Linux PTY での raw モード復元と `settings.lock` 解放を検証。
- AC5: Node なし `PATH=/no-node-runtime` で全 `tui.rs` 結合試験、`cargo test -p ts5250-server --offline --locked`、`DISPLAY=:98 aidev smoke` を実行。
