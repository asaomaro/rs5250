# Test Result — `20261212-native-cli-tui-linux`

- **対象 HEAD**: `b8d6070` (`feature/native-cli-tui-linux`, T1 `27dd8e8` + T2 `b8d6070`)
- **対象経路**: `T13.cli-tui-linux`（`linux x86_64`, 重み `1/28`）
- **実行環境**: Linux x86_64 (`PATH=/no-node-runtime` Node 非依存実行、実 Linux PTY、Xvfb `DISPLAY=:98`)

## 検証結果
1. `cargo fmt -p ts5250-server -- --check`: exit 0
2. `cargo test -j 2 -p ts5250-server --offline --locked`: exit 0（136 passed, 0 failed）
   - 単体試験 (`src/tui.rs`, 4 本): CLI 引数解析、`KeyParser`（UTF-8/CSI/SS3 分割再構成・64 文字分割・ESC 50ms タイムアウト）、`key_to_input_body`（TN5250/TN3270/VT 契約）、`render_frame`（`View` / `VersionedFrame`、`\r\n` 改行）
   - 結合試験 (`tests/tui.rs`, 5 本):
     - `tui_cli_help_errors_wrong_kind_and_busy_state`: `--help`・引数異常・存在しないセッション・`WrongKind`（printer セッション拒否）・`--scope shared` 解決・`settings.lock` 排他競合
     - `tui_tn5250_connect_render_mask_input_and_ctrl_q_disconnect`: 合成 TN5250 対向への接続、画面描画、`SECRET` 秘匿欄の非露出、文字入力＋`Enter` (`0xF1`) 往復、`Ctrl+Q` 切断と `settings.lock` 解放
     - `tui_tls_fail_closed_and_unreachable_host`: `--host-ca-der` なし／不一致 CA での TLS fail-closed（平文フォールバックなし）、到達不能ホストでのエラー終了と `settings.lock` 解放
     - `tui_shutdown_on_sigterm_eof_and_broken_pipe`: `SIGTERM`・`stdin` EOF・`stdin` 維持下の実 `stdout` `BrokenPipe`・`stdin` 維持下のホスト側 TCP 切断 (`HostClose`) の全 4 経路で終了コード 0・対向ソケット閉鎖・`settings.lock` 解放を確認
     - `tui_real_linux_pty_raw_mode_and_restore`: 実 Linux PTY (`pty.openpty()`) 上で raw モード（`ECHO` / `ICANON` OFF）遷移、秘匿欄非露出、`XY\r` 往復後の決定論的画面更新確認、`Ctrl+Q` 終了後の `termios` (`ECHO` / `ICANON`) 完全復元と `settings.lock` 解放を確認
3. `DISPLAY=:98 aidev smoke`: `smoke: pass (exit 0, 19 本)`
4. `aidev verify --strict`: `OK`

## 未検証・対象外範囲（進捗台帳の注記対象）
- TN3270 / VT の実ソケット結合試験（入力変換・フレーム描画は単体試験で確認済み）
- Windows コンソール (`T13.cli-tui-windows`)
- 実 IBM i ホストへの接続・OS IME 入力
