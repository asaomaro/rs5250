# Requirements — `20261212-native-distribution-linux`

## 目的
移行進捗台帳（`docs/migration/progress.json`）の `T14.install-linux`（`linux x86_64`, 重み `1/5`: 「配布物をクリーン環境へ導入しホスト接続する」）および `T14.update-linux`（`linux x86_64`, 重み `1/5`: 「配布物の更新・終了で新規データを保全する」）が受入済みの状態になること。
具体的には、Linux x86_64 向け配布アーカイブが Node.js 非依存で生成・検証でき、クリーン環境への初回導入・初回起動・ホスト接続・端末入力・正常終了・削除、ならびに新バージョンへの更新・失敗時ロールバック・再起動後の新規製品データ保全がすべて満たされている状態を達成する。

## 対象範囲
1. **OS/CPU・ランタイム要件の確定 (`docs/reference/linux-distribution.md`)**:
   - 対象 OS/CPU（Linux x86_64）、実行時ランタイム要件（glibc；デスクトップ版 `ts5250-desktop` は GTK3 + WebKitGTK 4.1 + X11/Wayland；サーバー単体 `ts5250-server`（HTTP サーバーおよび内蔵サブコマンド `tui` / `mcp-stdio` / `account-init`）は GTK/WebKit 不要）、Node.js 実行依存なし、および保存データ（`--state-dir`）と導入先（`--prefix`）の分離原則を明文化する。
2. **Linux x86_64 配布アーカイブ生成 (`scripts/package-linux.py`)**:
   - ビルド済み `ts5250-server`（サーバーおよび CLI/TUI・MCP サブコマンドを単一バイナリで提供）・`ts5250-desktop` バイナリ、静的 Web 資産（`ui/dist/` または指定 `--web-root`）、`install.sh`、`uninstall.sh`、`VERSION`、`MANIFEST.sha256`、`RUNTIME-REQUIREMENTS.md` を含む再配置可能な `.tar.gz` アーカイブを生成する（Node.js 不使用、Python 標準ライブラリのみ）。
3. **安全な導入・更新・削除スクリプト (`install.sh` / `uninstall.sh`, POSIX `sh`)**:
   - `install.sh --prefix <dir>`:
     - 導入・更新開始前に `MANIFEST.sha256` の全ファイル整合性を検証し、改ざん・破損・欠落がある場合は既存導入先へ一切触れず非ゼロ終了する（fail-closed）。
     - 一時ステージング領域へ展開・権限設定したのち、既存導入がある場合はバックアップと切替を行い、途中失敗（書込み不可等）時は直前の動作版をロールバック保全する。
     - 導入先（`--prefix`）のみを管理し、利用者の `--state-dir` には一切触れない。
   - `uninstall.sh --prefix <dir>`:
     - 導入したバイナリ・Web 資産・マニフェストをきれいに削除し、利用者の `--state-dir` は保持する。
4. **クリーン環境結合検証と受入反映 (`scripts/linux-distribution-smoke.py`, `aidev smoke`, `docs/migration/progress.json`)**:
   - 検証実行環境は Linux x86_64 の Xvfb（`DISPLAY=:98`）およびシステム Python（`/usr/bin/python3`）を用い、導入・起動・削除の各ステップは Node.js を含まない `PATH` で実行する。
   - **新規導入（`T14.install-linux`）**: アーカイブ生成 → リポジトリ外のクリーン一時ディレクトリへ展開 → Node なし PATH で `install.sh --prefix <dir>` 導入 → 導入先バイナリ（`ts5250-server` および Xvfb `:98` 上の `ts5250-desktop`）を Node なし PATH で初回起動 → 合成 TN5250 ホストへ接続・端末入力 (`Enter` `0xF1`) 往復 → 正常終了 → `uninstall.sh --prefix <dir>` で導入物が完全に削除され、同時に `--state-dir` が保持されることを確認。
   - **更新・失敗保全（`T14.update-linux`）**: v1 導入 → 起動・新規製品データ（認証アカウント・システム・セッション・外観・暗号化マクロ）保存 → 正常終了 → ①破損アーカイブでの更新失敗時に v1 バイナリと `--state-dir` がバイト単位で保全されること、②読取専用導入先での更新失敗時に既存導入と `--state-dir` が保全されること、③v2 アーカイブへの正常更新・再起動後に v1 で保存した全データがそのまま読み出せることを確認。
   - **既存回帰確認と台帳反映**: 新規 smoke に加え既存の `DISPLAY=:98 aidev smoke` を通過し、独立最終レビューの承認後に `docs/migration/progress.json` の `T14.install-linux` と `T14.update-linux` を受入済みへ更新する。

## 対象外（未検証として明記）
- Windows 配布物（`T14.install-windows`, `T14.update-windows`）
- macOS 配布範囲（`T14.macos`）
- 実 IBM i ホスト接続・OS IME 入力・ディストリビューション固有の `.deb`/`.rpm` パッケージ署名

## 受け入れ基準（AC）
- [ ] AC1: （OS/CPU・ランタイム要件と配布物生成）`docs/reference/linux-distribution.md` に Linux x86_64 の OS/CPU・ランタイム要件、Node 非依存境界、`--prefix` と `--state-dir` の分離原則が明記され、Node.js を使わず Python 標準ライブラリのみで動作する `scripts/package-linux.py` が `ts5250-server`・`ts5250-desktop`・Web 資産・`install.sh`・`uninstall.sh`・`VERSION`・`MANIFEST.sha256`・`RUNTIME-REQUIREMENTS.md` を含む `.tar.gz` を生成できる。
- [ ] AC2: （クリーン環境導入・初回起動・ホスト接続・端末入力・削除: `T14.install-linux`）リポジトリ外のクリーンディレクトリへ Node なし PATH で導入し、導入済み `ts5250-server` / `ts5250-desktop` を Node なし PATH で初回起動、合成 TN5250 ホスト接続と端末入力往復（`Enter` `0xF1`）を完了し、`uninstall.sh` で導入先をクリーン削除しつつ `--state-dir` を保持できる。
- [ ] AC3: （更新・終了・再起動後の新規製品データ保全: `T14.update-linux`）v1 導入後に保存した新規製品データ（認証アカウント・システム/セッション設定・外観・暗号化マクロ）が、v2 への更新・終了・再起動後も欠損なく保持・利用できる。
- [ ] AC4: （更新失敗時のロールバック・データ保全）改ざん／破損アーカイブ（SHA-256 不一致）および書込み不可導入先での更新失敗時に fail-closed で非ゼロ終了し、既存の v1 導入物および `--state-dir` の全ファイルが 1 バイトも損なわれず保全される。
- [ ] AC5: （結合検証・回帰確認・台帳更新）`DISPLAY=:98 /usr/bin/python3 scripts/linux-distribution-smoke.py` および既存の `DISPLAY=:98 aidev smoke` を通過し、独立最終レビューの承認後に `docs/migration/progress.json` の `T14.install-linux` と `T14.update-linux` を受入済みへ更新できる。
