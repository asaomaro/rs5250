# macOS arm64（GitHub Actions CI）配布要件と検証範囲

## 1. 対象 OS / CPU と検証環境
- **OS**: macOS（GitHub Actions `macos-latest`）
- **CPU**: Apple Silicon（`aarch64-apple-darwin` / arm64）
- **検証方式**: GitHub Actions `.github/workflows/macos-ci.yml` による自動ビルド・自動検証（移行元 `../ts5250` の `macos-latest` CI と同等の検証範囲）

## 2. 実行時ランタイム要件と Node.js 非依存境界
- **Node.js 実行依存なし**: `ts5250-server` / `ts5250-desktop` の起動、および配布アーカイブの導入・更新・削除のいずれにも Node.js は不要である。
- **フロントエンド資産（`share/web/`）**: 既存 Vue（`ui/`）を Bun で Node なしビルドした `ui/dist` を同梱する。
- **導入・更新・削除スクリプト（`install.sh` / `uninstall.sh`）**: POSIX `/bin/sh` と macOS 標準コマンド（`shasum -a 256`、`mkdir`、`cp`、`mv`、`rm`、`chmod`、`dirname`、`sort`）のみで動作する。

## 3. 配置境界と導入・更新・削除手順
- `--prefix <absolute-dir>` に `bin/ts5250-server`、`bin/ts5250-desktop`、`share/web/`、`VERSION`、`MANIFEST.sha256`、`RUNTIME-REQUIREMENTS.md`、`uninstall.sh` を配置する。
- 利用者データ（アカウント・接続設定・外観・暗号化マクロ等）は `--state-dir <dir>` に分離して保存し、`install.sh` / `uninstall.sh` は `--state-dir` を一切変更・削除しない。
- 更新時は `MANIFEST.sha256` 検証を先に行い、改ざん・破損アーカイブでは既存の `--prefix` と `--state-dir` を保全したまま失敗終了する。

## 4. 対象外・未検証範囲（実機不在による明示境界）
実機 macOS 環境が存在しないため、以下は対象外・未検証として区別する。
- macOS 実機での GUI WebView（WKWebView）端末操作、OS IME 実打鍵、OS 印刷ダイアログ
- Apple 公証（notarization）・コード署名・`.dmg` パッケージング
- Intel Mac（`x86_64-apple-darwin`）固有のビルド・検証
- 実 IBM i ホスト接続
