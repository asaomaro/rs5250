# Linux x86_64 配布要件と導入・更新手順

## 1. 対象 OS / CPU
- **OS**: Linux（glibc 系、`x86_64-unknown-linux-gnu`）
- **CPU**: x86_64

## 2. 実行時ランタイム要件と Node.js 非依存境界
- **Node.js 実行依存なし**: 製品バイナリの起動、配布物の導入・更新・削除のいずれにも Node.js は不要である。フロントエンド（既存 Vue 再利用資産 `ui/dist/`）のビルド時ツールチェーンは製品実行環境から分離されている。
- **`ts5250-server`**（HTTP サーバーおよび内蔵サブコマンド `account-init` / `mcp-stdio` / `tui`）:
  - 動的リンク依存: `libc.so.6`, `libm.so.6`, `libgcc_s.so.1`, `/lib64/ld-linux-x86-64.so.2` のみ。
  - GTK、WebKit、OpenSSL、Node.js は不要（TLS は `rustls`）。
- **`ts5250-desktop`**（Tauri v2 / WebKitGTK 4.1 埋め込みデスクトップアプリ）:
  - 上記に加え、GTK 3（`libgtk-3.so.0`）、WebKitGTK 4.1（`libwebkit2gtk-4.1.so.0` / `libjavascriptcoregtk-4.1.so.0`）、libsoup 3（`libsoup-3.0.so.0`）、D-Bus（`libdbus-1.so.3`）、および X11 または Wayland 表示環境が必要。
  - Node.js は不要。
- **導入・更新・削除スクリプト（`install.sh` / `uninstall.sh`）**:
  - POSIX `sh`（`/bin/sh`）と標準コアユーティリティ（`sha256sum`, `mkdir`, `cp`, `mv`, `rm`, `rmdir`, `chmod`, `dirname`, `sort`）のみで動作する。Python や Node.js は不要。

## 3. 配置境界（`--prefix` と `--state-dir` の分離）
- **導入先（`--prefix <dir>`）**:
  - `bin/ts5250-server`, `bin/ts5250-desktop`, `share/web/`, `VERSION`, `MANIFEST.sha256`, `RUNTIME-REQUIREMENTS.md`, `uninstall.sh` を配置する。
  - `install.sh` / `uninstall.sh` が管理するのは `--prefix` 配下の配布物のみである。
- **保存データ領域（`--state-dir <dir>`）**:
  - 認証アカウント、システム定義、セッション定義、外観設定、暗号化マクロ、設定暗号鍵などの利用者データは `--state-dir` に保存される。
  - `install.sh` および `uninstall.sh` は `--state-dir` を一切参照・変更・削除しない。

## 4. 配布アーカイブの生成（開発側）
開発環境では Python 3 標準ライブラリのみを用いる `scripts/package-linux.py` で再配置可能な `.tar.gz` を生成する（Node.js 不使用）。

```sh
python3 scripts/package-linux.py \
  --version 0.1.0 \
  --server-bin target/debug/ts5250-server \
  --desktop-bin target/debug/ts5250-desktop \
  --web-root ui/dist \
  --output /tmp/rs5250-0.1.0-linux-x86_64.tar.gz
```

アーカイブ内の `MANIFEST.sha256` は `--prefix` へ導入される全ペイロードファイル（`bin/*`, `share/web/*`, `VERSION`, `RUNTIME-REQUIREMENTS.md`, `uninstall.sh`）の SHA-256 を記録しており、展開ディレクトリでも導入先 `--prefix` でも `sha256sum -c MANIFEST.sha256` で整合性を検証できる。

## 5. 導入・起動・更新・削除手順
### 新規導入・更新
```sh
tar -xzf rs5250-0.1.0-linux-x86_64.tar.gz
sh rs5250-0.1.0-linux-x86_64/install.sh --prefix /opt/rs5250
```
- `install.sh` は `--prefix` へ触れる前に `MANIFEST.sha256` の全ファイル整合性を検証し、改ざん・破損・欠落がある場合は非ゼロ終了する（fail-closed）。
- 更新時は一時ステージングと既存バックアップを用いて切替え、途中失敗時は直前の動作版へロールバックして非ゼロ終了する。

### 起動（サーバー / デスクトップ）
```sh
/opt/rs5250/bin/ts5250-server --web-root /opt/rs5250/share/web --state-dir "$HOME/.local/share/rs5250"
/opt/rs5250/bin/ts5250-desktop --web-root /opt/rs5250/share/web --state-dir "$HOME/.local/share/rs5250"
```

### 削除
```sh
sh /opt/rs5250/uninstall.sh --prefix /opt/rs5250
```
- `uninstall.sh` は `$PREFIX/MANIFEST.sha256` に記録された導入ファイルとマニフェスト本体のみを削除し、空になったディレクトリだけを `rmdir` で除去する。`--state-dir` は保持される。

## 6. 結合検証手順
```sh
DISPLAY=:98 /usr/bin/python3 scripts/linux-distribution-smoke.py
```

## 7. 対象外・未検証範囲
- Windows 配布物（`T14.install-windows`, `T14.update-windows`）
- macOS 配布範囲（`T14.macos`）
- 実 IBM i ホスト接続、OS IME 入力、およびディストリビューション固有パッケージ（`.deb` / `.rpm`）の署名
