# 設計: PUB400 実機での TN5250 拡張画面・プリンター検証

## 1. 方針と再利用境界
- 新規の汎用検証基盤を作らず、既存の `crates/server/examples/display_session_probe.rs`・`scripts/tn5250-session-live.py`・`scripts/tests/test_tn5250_session_live.py` を拡張して再利用する。
- 既存 3 シナリオ（`anonymous` / `manual_signon` / `seeded_signon`）のトップレベル・`evidence` JSON スキーマは一切変更しない。
- 秘密境界: 接続先・ユーザー名・パスワード・割当装置名・実機画面本文はメモリ内のみで扱い、stdout/stderr/証跡へ一切出力しない。出力は固定キーの真偽値・固定エラー分類文字列のみとする。
- 全体タイムアウト: 既存 `PROBE_TIMEOUT`（75 秒）を全シナリオの上限とし、各画面遷移待機・プリンター起動待機・帳票待機はそれぞれ 15 秒の個別上限（`STEP_TIMEOUT = 15s`）を適用する。

## 2. 追加シナリオ設計（`crates/server/examples/display_session_probe.rs`）

### 2.1 `enhanced_live`（AC1）
- 接続: `DisplayOptions::new(DisplayConfig::new(37, ScreenSize::Standard24x80))` に `profile: DisplayProfile::Enhanced` と `SeededProvider`（`password_level` 指定）を設定し、PUB400 へ接続する。
- 手順と判定基準:
  1. `seeded_signon` と同様にメインメニュー到達（`authenticated_menu: true`）を待機する。
  2. コマンド欄へ `DSPJOB` を入力して `AidKey::F4` を送信し、次世代画面でアンロック状態かつラベルに `DSPJOB` または `DISPLAY JOB` が含まれることで `prompt_opened: true` と判定する（15 秒上限）。
  3. プロンプト画面で `AidKey::F1` を送信し、次世代画面でアンロック状態かつ `screen.windows().len() > 0` またはラベルに `HELP` が含まれることで `help_opened: true` と判定する（15 秒上限）。
  4. `AidKey::F12`（ヘルプ終了）→ 必要に応じ `AidKey::F3`（プロンプト終了）を送信し、メインメニュー復帰（コマンド欄存在かつ `MAIN` / `MENU` 表示）で `returned_to_menu: true` と判定する（各 15 秒上限）。
  5. コマンド欄から `SIGNOFF` を送信し、`signoff_confirmed` を確認後、`session.close().await`（`local_stopped: true`）で終了する。
- 各ステップで受信した全 `DisplayUpdate` について `screen.windows().len() > 0` → `window_observed`、`screen.selections().len() > 0` → `selection_observed`、`screen.scrollbars().len() > 0` → `scrollbar_observed` を累積記録する。
- 途中失敗・タイムアウト時のクリーンアップ: 認証後ステップで失敗・タイムアウトした場合はベストエフォートで `session.close().await` を実行して `local_stopped` を更新し、固定エラー分類（既存 `ERRORS` + `enhanced_step_timeout` / `enhanced_navigation`）を返す。
- 出力スキーマ: 既存トップレベル（`version`, `scenario`, `ok`, `error`, `evidence`）に加え、成功・失敗いずれの場合も必ず `enhanced` オブジェクトを出力する:
  - `enhanced_profile`, `prompt_opened`, `help_opened`, `window_observed`, `selection_observed`, `scrollbar_observed`, `returned_to_menu`（すべて `bool`）。

### 2.2 `printer_live`（AC2）
- 接続: `PrinterSession::connect`（`PrinterOptions::new(37)`, `PrinterOutputPolicy::Confirm { timeout: 15s, max_held_events: 16, max_held_bytes: 65536 }`）で PUB400 へ接続し、15 秒上限で `PrinterState::Ready(startup)` を待機する。
  - ホスト拒否・異常終了時は固定エラー分類（`printer_startup_rejected` / `printer_device_in_use` / `printer_transport` / `printer_timeout` / `printer_closed`）を設定し、必ず `printer.close().await` を実行して `printer_closed: true` として終了する。
  - `PrinterState::Ready(startup)` で装置名が空（`device_assigned: false`）の場合は `printer_device_missing` エラーとし、`printer.close().await` 後に終了する。
- 関連付け表示と印刷手順:
  1. 割当装置名（UTF-16、出力禁止）を `DisplayOptions::associated_printer` に、`profile: DisplayProfile::Enhanced` を設定し、`seeded_signon` で表示セッションを接続する（`associated_display_connected: true`、`authenticated_menu: true`）。
  2. メインメニューのコマンド欄から自身のジョブのみを読み取り出力する `DSPJOB OUTPUT(*PRINT)` + `AidKey::Enter` を送信する（`print_command_submitted: true`）。
  3. 15 秒上限で `printer.next_job().await` を待機する:
     - 帳票受信時: `job_received: true`。SCS 復号ページ数 > 0 なら `scs_pages_nonzero: true`。`PrinterJobReply::Awaiting(token)` に対し、ページ数 > 0 の場合は `PrinterDecision::Written`、0 の場合は `PrinterDecision::Failed` を 15 秒上限で送信し、`PrinterReplyDelivery::Flushed` なら `reply_flushed: true`。
     - 15 秒以内に帳票が届かない場合: `printer_job_timeout` エラーを記録し、クリーンアップへ進む。
  4. クリーンアップ（成功・途中失敗・タイムアウト共通）: 表示セッションが開いている場合はベストエフォートで `SIGNOFF` を試みてから `display.close().await`（`local_stopped` 更新）、続いて必ず `printer.close().await`（`printer_closed: true`）を実行する。
- 出力スキーマ: 既存トップレベルに加え、成功・失敗いずれの場合も必ず `printer` オブジェクトを出力する:
  - `printer_ready`, `device_assigned`, `associated_display_connected`, `print_command_submitted`, `job_received`, `scs_pages_nonzero`, `reply_flushed`, `printer_closed`（すべて `bool`）。

## 3. ハーネスと単体試験（`scripts/tn5250-session-live.py`, `scripts/tests/test_tn5250_session_live.py`）
- `SCENARIOS` に `"enhanced_live"`, `"printer_live"` を追加（いずれも `password_level` 必須）。
- `ERRORS` に追加する固定エラー分類: `enhanced_step_timeout`, `enhanced_navigation`, `printer_startup_rejected`, `printer_device_in_use`, `printer_device_missing`, `printer_transport`, `printer_timeout`, `printer_job_timeout`, `printer_reply_failed`, `printer_closed`。
- `decode()` 検証規則:
  - 既存 3 シナリオはトップレベル 5 キー（`version`, `scenario`, `ok`, `error`, `evidence`）のみ許可（厳密後方互換）。
  - `enhanced_live` はトップレベルに `enhanced` を必須とし、因果整合を検証する:
    - `enhanced_profile` は常に `True`（接続試行時）または `not connected` 時は任意、`prompt_opened => authenticated_menu`、`help_opened => prompt_opened`、`returned_to_menu => help_opened`、`ok => (authenticated_menu and prompt_opened and help_opened and returned_to_menu and signoff_confirmed and local_stopped)`。
  - `printer_live` はトップレベルに `printer` を必須とし、因果整合を検証する:
    - `device_assigned => printer_ready`、`associated_display_connected => device_assigned`、`print_command_submitted => authenticated_menu`、`job_received => print_command_submitted`、`scs_pages_nonzero => job_received`、`reply_flushed => job_received`、`ok => (printer_ready and device_assigned and associated_display_connected and print_command_submitted and job_received and scs_pages_nonzero and reply_flushed and signoff_confirmed and local_stopped and printer_closed)`。
- `scripts/tests/test_tn5250_session_live.py` に `enhanced_live` / `printer_live` の正常系・異常系（ホスト拒否・因果不整合拒否）の単体試験を追加する。

## 4. 両 OS 実行と台帳更新
- **AC3（両 OS 実測・非退行）**:
  - Linux: `cargo build -p ts5250-server --example display_session_probe --offline --locked` 後、`.env.pub400-verification.local` を環境プロバイダー経由で渡し `enhanced_live` / `printer_live` を実行。既存 `--self-check`・`test_tn5250_session_live.py`・`aidev smoke` の非退行を確認する。
  - Windows: Windows ツールチェーンで `display_session_probe.exe` をビルドし、Windows ネイティブ Python (`py -3 -I`) から同じ `tn5250-session-live.py` で `enhanced_live` / `printer_live` を実行する（WSL Python による kill relay を使わない）。
- **AC4（進捗台帳・参照文書更新）**:
  - 実測結果と独立最終レビューに従い、`docs/migration/snapshots/before-20261218-pub400-live.json` を保存のうえ `docs/migration/progress.json` / `progress.md` / `docs/reference/t10-codebase-comparison.md` を誠実に更新し、`migration-progress.py --check` と `test_migration_progress.py` を通過させる。
