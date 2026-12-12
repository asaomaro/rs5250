# Requirements — `20261212-native-cli-tui-linux`

## Goal
`ts5250-server` にネイティブ CLI/TUI サブコマンド（`ts5250-server tui`）を追加し、Node.js 依存なし・HTTP リスナー非起動で保存済み端末セッション（5250 / TN3270 / VT）へ接続し、ANSI 画面描画・キー入力・秘匿入力欄マスク維持・明示切断および資源解放までを Linux 上で完了できる状態にする（移行受入経路 `T13.cli-tui-linux`）。

## Scope
- `crates/server/src/tui.rs`（新規）、`crates/server/src/lib.rs`、`crates/server/src/main.rs`、`crates/server/src/application/mod.rs` を実装し、`ts5250-server tui --state-dir <directory> --session <id> [--scope personal|shared] [--host-ca-der <file>]` を提供する。
- 既存の `SettingsStore`・`HostTrust`・`Authority::local()`・`application::Api`・`application::terminals::{call_start, call_snapshot, call_input, call_disconnect}` をインプロセス再利用し、HTTP リスナーを起動しない。
- 実バイナリ `ts5250-server tui` を Node なし `PATH=/no-node-runtime` で起動するサブプロセス結合試験（パイプおよび Linux 実 PTY を含む）`crates/server/tests/tui.rs` を追加する。

## Out of Scope
- 旧 Node.js 版 CLI/TUI のフラグ互換、旧設定形式の自動変換・初回移行処理。
- 新規外部クレートの追加（`--offline --locked` を維持する）。
- Windows x86_64 コンソール仮想端末（`T13.cli-tui-windows` は別経路）および実 IBM i 実機接続検証。TN3270 / VT は `VersionedFrame` 描画・プロトコル別入力変換を単体試験で確認し、実ソケット結合試験の対象は固定対向合成 TN5250 とする（未確認範囲は証跡へ明記する）。

## Acceptance Criteria
- [ ] AC1: (CLI 入口・スコープ解決・HTTP 非待受け・エラー分類)
  `ts5250-server tui --state-dir <directory> --session <id> [--scope personal|shared] [--host-ca-der <file>]` で起動でき、`--web-root` を要求せず HTTP リスナーを一切待受けない。`--scope` 省略時の既定値は `personal`（`Scope::LocalPersonal`）とし、`--scope shared` で共有スコープのセッションを `call_start` へ渡せる。`ts5250-server --help` に `tui` を記載し、`ts5250-server tui --help` / `-h` は使い方を `stderr` へ出力して終了コード `0` で終了する。必須引数欠落・重複フラグ・空値・不正オプション・不正 `--scope`・読込不能 `--host-ca-der`・不正/ロック競合中の `--state-dir`・存在しない `--session`・表示セッション以外（例: printer の `WrongKind`）は、機密や生引数を露出せずに `stderr` へ固定分類エラーを出し非 0 終了する。
- [ ] AC2: (ANSI 画面描画・プロトコル別キー入力変換・秘匿欄保護・読取境界耐性)
  接続後、`call_snapshot` が返す秘匿マスク済みスナップショット（TN5250 の `View` および TN3270/VT の `VersionedFrame`）を ANSI/VT100 エスケープシーケンスで `stdout` へ描画し、ステータスバーおよびカーソル位置を更新する。`stdin` から受信した印字可能 UTF-8 文字・Enter (`\r`/`\n`)・Tab (`\t`)・Shift+Tab (`\x1b[Z`)・矢印 (`\x1b[A/B/C/D`)・Backspace (`\x7f`/`\x08`)・Delete (`\x1b[3~`)・Home/End (`\x1b[H`/`\x1b[F`)・PageUp/PageDown (`\x1b[5~`/`\x1b[6~`)・F1〜F12（VT100 `\x1bOP`〜`\x1bOS` および xterm `\x1b[11~`〜`\x1b[24~`）をプロトコル別のネイティブ入力（VT は `input_version` を使用、未対応キーは安全無視）へ変換して送信し、合成 TN5250 ホストへ AID（例: `Enter` `0xF1`）が届く。`read()` 境界を跨ぐマルチバイト UTF-8 やエスケープシーケンスを正しく復元し、単独 `ESC`・未知エスケープシーケンス・不正 UTF-8 バイト列はパニックせず安全に無視する。5250/TN3270 の秘匿入力欄の内容は `stdout`・`stderr` のいずれにも一切出力されない。
- [ ] AC3: (TLS fail-closed・接続失敗・実行中切断・`stty` 失敗の安全な終了)
  - `Security::Tls` 設定で `--host-ca-der` 未設定または未信頼 CA の場合は平文へフォールバックせず失敗し、固定分類エラーを `stderr` へ出力して `settings.lock` を解放したうえで非 0 終了する。
  - 起動時接続失敗・到達不能・タイムアウト、および実行中の通信異常（`state == "failed"`）は、TTY 設定を復元し `settings.lock` を解放したうえで固定分類エラーを `stderr` へ出して非 0 終了する。
  - 実行中のホスト側正常切断（`state == "closed"`）は、TTY 設定を復元し `settings.lock` を解放して終了コード `0` で終了する。
  - TTY 接続時に `/bin/stty -g` または `/bin/stty raw -echo` が失敗した場合は、未変更または保存済み設定を復元したうえで `stderr` へ固定分類エラーを出し、`settings.lock` を解放して非 0 終了する（fail-closed）。
- [ ] AC4: (切断・シグナル・EOF・TTY 復元と資源解放)
  `Ctrl+Q` (`0x11`)、`Ctrl+C` (`0x03`)、`stdin` EOF、または `SIGINT`/`SIGTERM` を受信したとき、アクティブな端末セッションを `call_disconnect`＋`Api::shutdown()` で停止し、TTY を raw モードへ切り替えていた場合は元の設定とカーソル表示を確実に復元し、`Writes` 完了待機と `settings.lock` 解放を終えて終了コード `0` で終了する（`stdout` `BrokenPipe` でもパニックせず同じ全後始末を終えて終了コード `0` で終了する）。
- [ ] AC5: (Node なしサブプロセス / Linux PTY 結合検証と既存退行なし)
  Node を含まない `PATH=/no-node-runtime` でコンパイル済み `ts5250-server tui` を起動する `crates/server/tests/tui.rs`（実 Linux PTY での raw モード復元・キー入力・画面描画・秘匿欄保護・切断を含む）および `VersionedFrame`/入力パーサ単体試験が AC1〜AC4 を検証し、`cargo test -p ts5250-server --offline --locked` および `aidev smoke` がすべて通る。
