# タスク結果記録: 20261218-native-tn5250-pub400-live

## T1: `enhanced_live` / `printer_live` シナリオ・ハーネス・契約試験実装
- 変更ファイル:
  - `crates/server/examples/display_session_probe.rs`（`EnhancedLive`・`PrinterLive` シナリオ、`STEP_TIMEOUT = 15s`、途中失敗時クリーンアップ、固定分類レシート）
  - `scripts/tn5250-session-live.py`（`enhanced_live`・`printer_live` 受理・因果整合検証、既存 3 シナリオの後方互換維持）
  - `scripts/tests/test_tn5250_session_live.py`（`enhanced_live`・`printer_live` 契約試験追加）
- 検証結果:
  - `cargo build -p ts5250-server --example display_session_probe --offline --locked` — PASS（警告 0）
  - `/usr/bin/env PATH=/no-node-runtime target/debug/examples/display_session_probe --self-check` — PASS (`{"version":1,"ok":true,"network":false}`)
  - `python3 -I scripts/tests/test_tn5250_session_live.py` — 6/6 PASS

## T2: Linux / Windows ネイティブ PUB400 実機検証と Save Screen 実機互換修正
- 実機検証で判明した `crates/tn5250` の実 IBM i 互換不具合と修正:
  - 初回 PUB400 `enhanced_live` で `DSPJOB` + `F4` プロンプトまでは到達したものの、`F1`（ヘルプ）送信時に PUB400 から `SAVE SCREEN (0x04 0x02)` を受信し、`crates/tn5250/src/datastream/saved.rs` が未圧縮 23,187 バイトの `N5SF` v2 を返送した直後に PUB400 が TCP 切断（`TransportError { phase: Read, failure: Eof }`）する現象を `TraceCapture` で実測確認。
  - `crates/tn5250/src/datastream/saved.rs` に可逆 RLE 圧縮セル符号化（`N5SF` v3、v2 復号互換維持）を実装し、Save Screen 応答を約 16〜25 分の 1（空画面 63 B / 実用画面 ~1.2 KB）へ縮小。既存単体・結合試験（`crates/tn5250` 全 410 単体試験＋全結合試験）のハードコード旧サイズ箇所を更新し全件通過を確認。
  - 併せて `display_session_probe.rs` で PUB400 ログイン後の `SIGN-ON INFORMATION` / `PRESS ENTER TO CONTINUE` 画面と `PUB400` メニュー判定、`PrinterOptions::authentication`（`SeededProvider`）付与を反映。
- Linux ネイティブ PUB400 実測結果:
  - `python3 -I scripts/tests/test_tn5250_session_live.py` — 6/6 PASS
  - `enhanced_live`（`--env-prefix PUB400 --password-level 3 --repeat 2`）: **2/2 PASS** (`ok: true`, `enhanced_profile: true`, `prompt_opened: true`, `help_opened: true`, `returned_to_menu: true`, `signoff_confirmed: true`, `local_stopped: true`、`window_observed`/`selection_observed`/`scrollbar_observed` は標準 `DSPJOB`+`F4`/`F1` では `false`)
  - `printer_live`（`--env-prefix PUB400 --password-level 3 --repeat 1`）: `ok: false`, `error: "printer_startup_rejected"`, `printer_closed: true`（`SeededProvider` 認証付きでも PUB400 側が仮想 `IBM-3812-1` プリンター起動を `StartupRejected` で拒否することを実測確認）
- Windows ネイティブ PUB400 実測結果（`cargo.exe` ビルド + Windows ネイティブ `py.exe -3 -I`）:
  - `py.exe -3 -I scripts/tests/test_tn5250_session_live.py` — 6/6 PASS
  - `enhanced_live`（`--env-prefix PUB400 --password-level 3 --repeat 2`）: **2/2 PASS**（Linux と同一レシート・全項目一致）
  - `printer_live`（`--env-prefix PUB400 --password-level 3 --repeat 1`）: `ok: false`, `error: "printer_startup_rejected"`, `printer_closed: true`（Linux と同一のホスト側拒否を実測確認）
- 非退行確認:
  - `cargo test -p ts5250-tn5250 --features client,printer --offline --locked` — 全単体（410 件）・全結合試験 PASS
  - `env -u WAYLAND_DISPLAY DISPLAY=:98 GDK_BACKEND=x11 aidev smoke` — 19/19 PASS（後続実行で確認）
