# Task Results — `20261212-native-distribution-linux`

## T1 (`docs/reference/linux-distribution.md`, `scripts/package-linux.py`)
- 対象: Linux x86_64 OS/CPU・ランタイム要件文書と Python 標準ライブラリのみの `.tar.gz` ビルダー（POSIX `sh` の `install.sh` / `uninstall.sh` を内蔵）。
- 検証:
  - `/usr/bin/python3 -I scripts/package-linux.py --version 0.1.0 --output /tmp/test-rs5250-0.1.0.tar.gz` → exit 0 (`payload_count=18`, `archive_entry_count=20`)
  - 展開後 `sh -n install.sh` / `sh -n uninstall.sh` → exit 0
  - `sh install.sh --prefix /tmp/test-rs5250-prefix` → exit 0、導入先 `sha256sum -c MANIFEST.sha256` → exit 0
  - `sh /tmp/test-rs5250-prefix/uninstall.sh --prefix /tmp/test-rs5250-prefix` → exit 0、`/tmp/test-rs5250-prefix` 完全削除確認
  - 独立 `taskcheck` round 1 (5件) / round 2 (2件) の全指摘を修正済み。
