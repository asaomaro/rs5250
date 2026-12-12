# Design — `20261212-native-vue-windows-ui`

## 1. Windows Microsoft Edge CDP 共通ドライバ設計（AC2, AC3）
- `scripts/customization-webview-smoke.py` および `scripts/host-ui-webview-smoke.py` で:
  - `if sys.platform != "win32":` のみ `import gi` / `Gtk` / `WebKit2` を読み込む（Linux WebKitGTK 経路を 100% 維持）。
  - `sys.platform == "win32"` 時は、`msedge.exe` の絶対パスを `%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe` → `%ProgramFiles%\Microsoft\Edge\Application\msedge.exe` → `shutil.which("msedge")` の順で解決し（Node なし `PATH` 下でも確実に起動可能）、空きループバックポートを確保して隔離一時プロファイル（`tempfile.mkdtemp`）付きで `<msedge.exe> --headless=new --no-first-run --no-default-browser-check --disable-gpu --user-data-dir=<tmp> --remote-debugging-port=<port> --window-size=1200,760 <url>` を起動する。`http://127.0.0.1:<port>/json/list` から対象ページの `webSocketDebuggerUrl` が現れるまで待機（上限 15 秒）し、標準ライブラリのみの `_EdgeCdpSession`（RFC 6455 マスク付きクライアント、全フレーム 4 バイトマスク適用、PING→PONG、継続フレーム連結）で接続する。`close()` 時は WebSocket 閉鎖・`msedge.exe` 終了（terminate→wait→kill）・一時プロファイル削除（`ignore_errors=True`）を必ず実行する。
  - `Harness`（`customization-webview-smoke.py`）および `WebViewDriver`（`host-ui-webview-smoke.py`）の公開メソッド（`eval_js`, `reload`, `pump`, `wait_until`, `wait_js`, `close`）を Windows 分岐で同一契約のまま実装し、既存の全 Vue DOM アサーションおよびサーバー/ピア検証ロジックを一切変更せず再利用する。
  - `start_server` / `account-init` で Windows 時は `PATH = C:\Windows\System32;C:\Windows`（Node なし）および `encoding="utf-8", errors="replace"` を使用し、既定 `--server` を `Path(tempfile.gettempdir()) / "rs5250-win-target" / "debug" / "ts5250-server.exe"` とする（Linux 既定 `target/debug/ts5250-server` は維持）。

## 2. 検証手順（AC1〜AC4）
1. **Windows MSVC サーバー結合試験 (AC1)**:
   `cargo.exe test -j 4 -p ts5250-server --test customization --test host_api --offline --locked --target-dir "$env:TEMP\rs5250-win-target"`（`customization` 3 passed + `host_api` 5 passed、警告 0）
2. **`T13.customization-windows` (AC2)**:
   `C:\Windows\py.exe -3 -I scripts\customization-webview-smoke.py`（`ts5250-server.exe --web-root ui\dist` + Edge CDP、Node なし PATH、サーバー再起動後のテーマ永続化・キー割当・暗号化マクロ記録/再生/削除すべて通過）
3. **`T13.host-ui-windows` (AC3)**:
   `C:\Windows\py.exe -3 -I scripts\host-ui-webview-smoke.py`（`ts5250-server.exe --web-root ui\dist` + Edge CDP、Node なし PATH、全 5 ペイン・422・409 TLS fail-closed・ログアウト消去・旧 URL 0 件すべて通過）
4. **Linux 非回帰・証跡・独立最終レビュー・台帳更新 (AC4)**:
   - `DISPLAY=:98 /usr/bin/python3 scripts/customization-webview-smoke.py`
   - `DISPLAY=:98 /usr/bin/python3 scripts/host-ui-webview-smoke.py`
   - `DISPLAY=:98 aidev smoke`
   - 対象 HEAD・`ts5250-server.exe` SHA-256・全コマンドと出力・未確認範囲を `task-results.md` / `test-result.md` へ記録し、独立最終レビュー承認後に前回スナップショット `docs/migration/snapshots/before-20261212-vue-windows-ui.json` を保存して `docs/migration/progress.json` の `T13.customization-windows` および `T13.host-ui-windows` を受入済みへ更新し、`migration-progress.py --write`/`--check` と `test_migration_progress.py` を通過させる。

## 3. 要件（AC）との対応
- AC1 → 2 節 1 項
- AC2 → 1 節 + 2 節 2 項
- AC3 → 1 節 + 2 節 3 項
- AC4 → 2 節 4 項
