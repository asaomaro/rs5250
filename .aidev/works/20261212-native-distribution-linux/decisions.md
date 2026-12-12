# Decisions — `20261212-native-distribution-linux`

- **D1: 配布アーカイブのビルダーとインストーラーの言語分離**
  - ビルダー（`scripts/package-linux.py`）は開発側の Python 3 標準ライブラリのみを使用し、Node.js を使わない。
  - アーカイブ同梱の `install.sh` / `uninstall.sh` は純粋な POSIX `sh`（`/bin/sh`）で実装し、導入先クリーン環境に Python も Node.js も要求しない。
- **D2: `uninstall.sh` のマニフェスト限定削除と `--state-dir` 非接触**
  - `rm -rf "$PREFIX"` は利用者が誤って共有ディレクトリを指定した際に他ファイルや `--state-dir` を巻き込む危険があるため採用しない。
  - `MANIFEST.sha256` に記録された正規相対パスと `MANIFEST.sha256` 自体のみを削除し、ディレクトリは `rmdir` で空の場合のみ除去する。
- **D3: 更新時の fail-closed 事前検証とロールバック**
  - `install.sh` は `--prefix` に触れる前に `MANIFEST.sha256` の全件 SHA-256 検証を完了する。
  - 配置はステージング → バックアップ退避 → 切替の順に行い、途中失敗時はバックアップから全件復元して非ゼロ終了する。
- **D4: 既存スモーク (`aidev smoke`) との関係**
  - 配布物スモーク `scripts/linux-distribution-smoke.py` は独立スクリプトとして実行・検証し、既存の `DISPLAY=:98 aidev smoke` 19 件も回帰確認する。
