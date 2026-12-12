# Research — `20261212-native-distribution-linux`

## 調査対象と事実確認

### 1. 既存バイナリと動的リンク依存（実測）
`ldd` による `target/debug/ts5250-server` および `target/debug/ts5250-desktop` の動的ライブラリ依存を実測した（2026-12-12, Linux x86_64）。

- **`ts5250-server`**（HTTP サーバー + `account-init` / `mcp-stdio` / `tui` サブコマンド単一バイナリ）:
  - `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`, `/lib64/ld-linux-x86-64.so.2` のみ。
  - GTK / WebKit / OpenSSL / Node.js への実行時依存は一切ない（TLS は `rustls`）。
- **`ts5250-desktop`**（Tauri v2 / WebKitGTK 4.1 埋め込みデスクトップアプリ）:
  - `libgtk-3.so.0`, `libgdk-3.so.0`, `libwebkit2gtk-4.1.so.0`, `libjavascriptcoregtk-4.1.so.0`, `libsoup-3.0.so.0`, `libgio-2.0.so.0`, `libglib-2.0.so.0`, `libgobject-2.0.so.0`, `libcairo.so.2`, `libdbus-1.so.3`, `libX11.so.6` / `libwayland-client.so.0`, `libc.so.6`。
  - Node.js への実行時依存は一切ない。

### 2. 静的 Web 資産と起動オプション
- `ui/dist/` に既存 Vue 再利用ビルド済み静的資産（`index.html`, `embed.html`, `assets/*`, favicon 類）が存在し、`ts5250-server` および `ts5250-desktop` はともに `--web-root <dir>` と `--state-dir <dir>` を受け付ける。
- `crates/server/src/main.rs` および `crates/desktop/src/main.rs` の両方が `--web-root`（静的 Web 資産）と `--state-dir`（製品保存データ：アカウント・システム・セッション・外観・暗号化マクロ・設定鍵等）を完全に分離して受け取る設計になっている。
- `ts5250-desktop` は `--smoke --close-on-ready` または `--smoke` で Xvfb `:98`（`GDK_BACKEND=x11`, `XDG_RUNTIME_DIR` 設定、Node なし PATH）から起動し、内部で同一プロセスの `ts5250-server` を起動して `window-ready` / `vue-ready` を stdout JSON 出力する。

### 3. 再配置可能な Linux 配布物と安全な更新の要件
- Linux x86_64 の標準的なクリーン環境（POSIX `sh` と `sha256sum`、`tar`、`cp`/`mv`/`rm`/`mkdir`/`chmod`）だけで追加ランタイム（Node.js や Python 等）なしに導入・更新・削除できる必要がある。
- したがって、配布アーカイブの**ビルド**には開発側の Python 3 標準ライブラリ（`scripts/package-linux.py`）を使い、配布アーカイブ内の **`install.sh` / `uninstall.sh` は純粋な POSIX `sh`（`/bin/sh`）** で記述する。これにより導入先マシンには Python も Node.js も不要となる。
- `install.sh` の更新時安全性:
  1. まず展開ディレクトリ内で `MANIFEST.sha256` を全件検証（`sha256sum` によるチェック、欠落・不一致・不正パスは即座に非ゼロ終了）。この段階では `--prefix` に一切触れない。
  2. `--prefix` の親・対象ディレクトリへの書込み可否を、一時ステージングディレクトリ作成（`mkdir -p "$PREFIX"` および `mktemp` / 一時ディレクトリ `".rs5250-stage.$$"`）で事前検証する。書込み不可なら既存導入先を変更せず非ゼロ終了する。
  3. ステージングへ `bin/ts5250-server`, `bin/ts5250-desktop`, `share/web/`, `VERSION`, `MANIFEST.sha256`, `RUNTIME-REQUIREMENTS.md`, `uninstall.sh` を配置・実行権限付与する。
  4. 既存の `bin/` / `share/web/` / メタファイルがある場合は `.rs5250-backup.$$` へ退避したうえで切替え、切替途中でエラーが発生した場合はバックアップから復元（ロールバック）して非ゼロ終了する。成功後にバックアップを削除する。
  5. `--prefix` のみを操作対象とし、`--state-dir` には一切触れない。
- `uninstall.sh` の安全性:
  - 導入時に記録した `MANIFEST.sha256` および自スクリプトが管理する `bin/ts5250-server`, `bin/ts5250-desktop`, `share/web/`, `VERSION`, `MANIFEST.sha256`, `RUNTIME-REQUIREMENTS.md`, `uninstall.sh` のみを削除し、空になった `bin/`・`share/`・`--prefix` ディレクトリを安全に `rmdir` する（`rm -rf "$PREFIX"` のような無差別削除は行わず、`--state-dir` や他ファイルを絶対に巻き込まない）。
