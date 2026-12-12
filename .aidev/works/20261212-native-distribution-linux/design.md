# Design — `20261212-native-distribution-linux`

## 1. 全体構成
Linux x86_64 配布物の要件文書、パッケージ生成スクリプト（POSIX `sh` の `install.sh` / `uninstall.sh` テンプレートを内蔵）、およびクリーン環境結合スモークを以下の 3 ファイルで構成する。

1. `docs/reference/linux-distribution.md`（AC1）
2. `scripts/package-linux.py`（AC1, AC2, AC3, AC4；アーカイブ内へ `install.sh` と `uninstall.sh` を生成同梱）
3. `scripts/linux-distribution-smoke.py`（AC2, AC3, AC4, AC5）

## 2. OS/CPU・ランタイム要件文書 (`docs/reference/linux-distribution.md`)
以下の節を明記する。
- **対象プラットフォーム**: Linux x86_64（glibc 系、`x86_64-unknown-linux-gnu`）。
- **実行時ランタイム要件**:
  - **Node.js 非依存**: 製品起動・導入・更新・削除のいずれにも Node.js は不要（開発・フロントエンドビルド時のツールと分離）。
  - **`ts5250-server`**（HTTP サーバー + `account-init` / `mcp-stdio` / `tui`）: `libc.so.6` / `libm.so.6` / `libgcc_s.so.1` のみ。GTK / WebKit / OpenSSL 不要。
  - **`ts5250-desktop`**: 上記に加え GTK 3 (`libgtk-3.so.0`), WebKitGTK 4.1 (`libwebkit2gtk-4.1.so.0`), libsoup 3 (`libsoup-3.0.so.0`), D-Bus (`libdbus-1.so.3`), X11 または Wayland 表示環境。
  - **導入・更新・削除スクリプト**: POSIX `sh` と標準コアユーティリティ（`sha256sum`, `mkdir`, `cp`, `mv`, `rm`, `rmdir`, `chmod`, `dirname`）。Python・Node.js 不要。
- **配置境界（`--prefix` と `--state-dir` の分離）**:
  - 導入先 `--prefix` は配布バイナリ・Web 資産・メタデータのみを保持し、更新・削除の対象となる。
  - 利用者の設定・アカウント・システム・セッション・外観・暗号化マクロ・暗号鍵は `--state-dir` に保存され、`install.sh` / `uninstall.sh` は `--state-dir` に一切触れない。
- **生成・導入・更新・削除・検証コマンド手順**と**対象外範囲**（Windows / macOS / 実 IBM i ホスト / OS IME / `.deb`・`.rpm` 署名）。

## 3. 配布アーカイブ生成 (`scripts/package-linux.py`)
- Python 3 標準ライブラリのみ（`argparse`, `hashlib`, `os`, `pathlib`, `stat`, `tarfile`, `io`, `sys`）。Node.js 不使用。
- `install.sh` および `uninstall.sh` は `scripts/package-linux.py` 内の POSIX `sh` テンプレート定数から生成し、アーカイブへ格納する。
- CLI 引数:
  - `--version <ver>`（必須。空文字・`/`・`..`・制御文字・空白を拒否）
  - `--server-bin <path>`（既定: `target/debug/ts5250-server`）
  - `--desktop-bin <path>`（既定: `target/debug/ts5250-desktop`）
  - `--web-root <path>`（既定: `ui/dist`）
  - `--requirements-doc <path>`（既定: `docs/reference/linux-distribution.md`）
  - `--output <path>`（出力 `.tar.gz` パス。必須）
- アーカイブ展開構造（トップディレクトリ `rs5250-<version>-linux-x86_64/`）:
  - `bin/ts5250-server`（mode `0755`）
  - `bin/ts5250-desktop`（mode `0755`）
  - `share/web/...`（`--web-root` 配下の通常ファイルを再帰格納。シンボリックリンクは拒否、mode `0644` / dir `0755`）
  - `VERSION`（`<version>\n`, mode `0644`）
  - `RUNTIME-REQUIREMENTS.md`（`--requirements-doc` の複製、mode `0644`）
  - `uninstall.sh`（POSIX `sh`, mode `0755`）
  - `install.sh`（POSIX `sh`, mode `0755`；導入専用スクリプトであり `$PREFIX` には配置しない）
  - `MANIFEST.sha256`（`$PREFIX` へ導入されるペイロード全ファイル — `bin/ts5250-server`, `bin/ts5250-desktop`, `share/web/...`, `VERSION`, `RUNTIME-REQUIREMENTS.md`, `uninstall.sh` — の `sha256  <relative-path>` 昇順一覧。`install.sh` と `MANIFEST.sha256` 自体は含まないため、展開ディレクトリでも導入先 `$PREFIX` でも同一の `sha256sum -c MANIFEST.sha256` が成立する。mode `0644`）
- 決定論的生成のためアーカイブ内エントリはパス昇順、mtime=0, uid=0, gid=0 に正規化し、出力時は同一ディレクトリ内の一時ファイルへ書いてから `os.replace` で原子配置する。

## 4. POSIX `sh` `install.sh` / `uninstall.sh` 仕様

### 4.1 `install.sh --prefix <dir>`
- 引数検証: `--prefix <dir>` のみ受付。空文字・相対パス（先頭が `/` でないパス）・ルート `/`・未知引数はすべて `exit 2` で拒否し、絶対パスのみを許可する（末尾 `/` は正規化除去）。
- **Step 1: ペイロード整合性検証（`--prefix` へ触れる前に実施）**:
  - スクリプト所在ディレクトリ `SRC_DIR` の `MANIFEST.sha256` が存在し非空であることを確認。
  - 各行を検査し、不正パス（先頭 `/` や `..` を含む相対パス、2 フィールド未満）があれば即座に `exit 1`。
  - 必須導入ファイル（`bin/ts5250-server`, `bin/ts5250-desktop`, `share/web/index.html`, `VERSION`, `RUNTIME-REQUIREMENTS.md`, `uninstall.sh`）が `MANIFEST.sha256` に含まれていることを確認する。
  - `(cd "$SRC_DIR" && sha256sum -c MANIFEST.sha256 >/dev/null 2>&1)` を実行。1 ファイルでも改ざん・破損・欠落があれば `--prefix` に一切触れず `exit 1`（fail-closed）。
- **Step 2: ステージング作成と配置**:
  - `mkdir -p "$PREFIX"` を試行。失敗時（親が書込み不可等）は `exit 1`。
  - `STAGE="$PREFIX/.rs5250-stage.$$"` を `mkdir "$STAGE"` で作成。失敗時（`$PREFIX` が読取専用等）は既存導入へ一切触れず `exit 1`。
  - ステージング配下へ `MANIFEST.sha256` の全ファイルと `MANIFEST.sha256` 自体をコピーし、`chmod 0755`（`bin/ts5250-server`, `bin/ts5250-desktop`, `uninstall.sh`）/ `0644`（その他）を設定する。失敗時は `$STAGE` を削除して `exit 1`。
- **Step 3: 既存バックアップと切替 + ロールバック**:
  - 切替対象は `VERSION`, `RUNTIME-REQUIREMENTS.md`, `MANIFEST.sha256`, `uninstall.sh`, `share/web`, `bin/ts5250-server`, `bin/ts5250-desktop` とする（`bin/` と `share/` は親ディレクトリとして必要に応じて `mkdir -p` する）。
  - `BACKUP="$PREFIX/.rs5250-backup.$$"` を作成し、既存の切替対象を1項目ずつ `$BACKUP` へ移動退避したのち、`$STAGE` から `$PREFIX` へ移動配置する。
  - 退避または配置の途中で 1 つでも失敗した場合（例: `$PREFIX/bin` が読取専用で `bin/ts5250-server` の退避に失敗した場合）は、`rollback()` 関数で新規配置済み項目を除去し `$BACKUP` 内の退避済み項目をすべて元の位置へ復元したのち `$STAGE` と `$BACKUP` を片付けて `exit 1`。
  - すべて成功したら `$STAGE` と `$BACKUP` を削除し、導入先で `(cd "$PREFIX" && sha256sum -c MANIFEST.sha256 >/dev/null 2>&1)` が成立する状態で `exit 0`。
- `--state-dir` は一切参照・変更しない。

### 4.2 `uninstall.sh --prefix <dir>`
- 引数検証: `--prefix <dir>` のみ受付。空文字・相対パス（先頭 `/` でない）・ルート `/`・未知引数はすべて `exit 2` で拒否し、絶対パスのみを許可する（4.1 節と統一）。
- `$PREFIX/MANIFEST.sha256` が存在しない場合は安全のため何も消さず `exit 1`（管理外ディレクトリ保護）。
- 削除対象は `$PREFIX/MANIFEST.sha256` に記載された正規相対パス（`..` や先頭 `/` を拒否）および `$PREFIX/MANIFEST.sha256` 自体に厳格限定する。
- 各ファイルを `rm -f` で削除したのち、配下の空ディレクトリ（`share/web` 配下、`share`、`bin`、および `$PREFIX` 自体）を `rmdir` のみで安全に除去する（非空なら残すため、万一他ファイルがあっても破壊しない）。`--state-dir` には一切触れない。

## 5. クリーン環境結合検証 (`scripts/linux-distribution-smoke.py`)
`DISPLAY=:98 /usr/bin/python3 scripts/linux-distribution-smoke.py` で以下を順に実行し、結果を JSON 出力して全項目合格時に `exit 0` を返す。導入・更新・起動・削除の各サブプロセス実行はすべて **Node.js を含まない最小 `PATH`**（`node` / `npm` / `npx` / `bun` を含まない専用 `bin-no-node/` ディレクトリのみ）で実行する。

1. **配布物生成（v1 = `0.1.0`, v2 = `0.1.1`）**:
   - `scripts/package-linux.py` を呼び出し、一時ワークスペースへ `rs5250-0.1.0-linux-x86_64.tar.gz` と `rs5250-0.1.1-linux-x86_64.tar.gz` を生成。
   - アーカイブ内容（必須ファイル一覧・`MANIFEST.sha256`・Node.js 関連ファイル不在）を検査。
2. **クリーン環境新規導入・初回起動・ホスト接続・入力・削除（`T14.install-linux`, AC2）**:
   - リポジトリ外のクリーン一時ディレクトリ（`/tmp/...`）へ v1 アーカイブを展開。
   - Node なし PATH で `sh install.sh --prefix <clean-prefix>` を実行し、導入先で `sha256sum -c MANIFEST.sha256` が成功することを確認。
   - 導入済み `<clean-prefix>/bin/ts5250-server --web-root <clean-prefix>/share/web --state-dir <clean-state> --port 0` を Node なし PATH で起動し、`/healthz` 応答と静的 Web 資産 `/` 取得を確認。
   - 合成 TN5250 ホスト（ローカル TCP ループバック、WTD で初期画面を送り AID を待つ固定対向）を立て、システム＋セッション登録 → `POST /api/terminals` 接続 → 画面テキスト取得 → `POST /api/terminals/{handle}/actions`（`Enter` `0xF1` 送信）→ 合成ホスト側で `0xF1` 受信と応答画面更新を検証 → `SIGTERM` で正常終了。
   - 続けて導入済み `<clean-prefix>/bin/ts5250-desktop --web-root <clean-prefix>/share/web --state-dir <clean-state> --smoke --close-on-ready` を Node なし PATH・`DISPLAY=:98`・`GDK_BACKEND=x11` で起動し、`window-ready` および `vue-ready`（`vue: true, health: true`）を確認して正常終了。
   - `<clean-prefix>/uninstall.sh --prefix <clean-prefix>` を Node なし PATH で実行し、`<clean-prefix>` が完全に削除されたこと、および `<clean-state>` のファイル群がバイト単位で保持されていることを確認。
3. **更新・失敗時ロールバック・再起動後の新規製品データ保全（`T14.update-linux`, AC3, AC4）**:
   - 新たな `<upd-prefix>` と `<upd-state>` を用意し、Node なし PATH で v1 を導入。
   - Node なし PATH で v1 の `ts5250-server account-init` による管理者アカウント作成 → `ts5250-server --accounts` 起動・サインイン → システム作成・セッション作成・外観設定 (`PUT /api/settings/appearance`)・暗号化マクロ作成 (`POST /api/macros`) を保存 → 正常終了。
   - この時点の `<upd-prefix>` 全ファイル SHA-256 スナップショットと `<upd-state>` 全ファイル SHA-256 スナップショットを記録。
   - **失敗系 1（破損／改ざんアーカイブ, Step 1 fail-closed）**: v2 展開物内の `share/web/index.html` を 1 バイト改ざんして Node なし PATH で `sh install.sh --prefix <upd-prefix>` を実行 → 非ゼロ終了、かつ `<upd-prefix>`（`VERSION == 0.1.0` 含む）と `<upd-state>` の全ファイル SHA-256 が 1 バイトも変化していないことを確認。
   - **失敗系 2（導入先ルート書込み不可, Step 2 fail-closed）**: `chmod 0555 <upd-prefix>` にして正常な v2 の `sh install.sh --prefix <upd-prefix>` を Node なし PATH で実行 → 非ゼロ終了、かつ `<upd-prefix>` と `<upd-state>` の全ファイル SHA-256 が 1 バイトも変化していないことを確認（検証後に `chmod 0755 <upd-prefix>` へ戻す）。
   - **失敗系 3（切替途中失敗による Step 3 ロールバック）**: `<upd-prefix>` は `0755` のまま `<upd-prefix>/bin` だけを `chmod 0555` にして正常な v2 の `sh install.sh --prefix <upd-prefix>` を Node なし PATH で実行 → Step 2 ステージング通過後の Step 3 切替途中（`VERSION` や `share/web` 退避後の `bin/ts5250-server` 退避）で失敗し、`rollback()` により全ファイルが v1 へ復元されて非ゼロ終了すること、`<upd-prefix>` と `<upd-state>` の全ファイル SHA-256 が 1 バイトも変化せず一時ディレクトリ（`.rs5250-stage.*` / `.rs5250-backup.*`）も残らないことを確認（検証後に `chmod 0755 <upd-prefix>/bin` へ戻す）。
   - **正常更新（v1 → v2）**: 正常な v2 の `sh install.sh --prefix <upd-prefix>` を Node なし PATH で実行 → `exit 0`、`VERSION == 0.1.1`、導入先 `sha256sum -c MANIFEST.sha256` 成立。
   - Node なし PATH で v2 の `ts5250-server --accounts --web-root <upd-prefix>/share/web --state-dir <upd-state> --port 0` を再起動し、v1 で作成した管理者アカウントでサインインし、システム・セッション・外観設定・暗号化マクロの全データが欠損なく読み出せることを確認して正常終了。
   - 最後に一時ディレクトリを片付ける。

## 6. 要件（AC）との対応
- AC1 → `docs/reference/linux-distribution.md` + `scripts/package-linux.py`
- AC2 → `install.sh` / `uninstall.sh` + `scripts/linux-distribution-smoke.py`（新規導入・初回起動・ホスト接続・入力・削除と `--state-dir` 保持）
- AC3 → `install.sh` + `scripts/linux-distribution-smoke.py`（v1→v2 更新・終了・再起動後の全製品データ保全）
- AC4 → `install.sh` + `scripts/linux-distribution-smoke.py`（改ざんアーカイブ、導入先書込み不可、および切替途中失敗の Step 3 ロールバックにおける fail-closed・バイト単位保全）
- AC5 → `scripts/linux-distribution-smoke.py` + `DISPLAY=:98 aidev smoke` + 独立最終レビュー + `docs/migration/progress.json` 更新
