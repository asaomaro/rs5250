# Task Results — `20261212-native-distribution-linux`

## T1 (`docs/reference/linux-distribution.md`, `scripts/package-linux.py`)
- 対象: Linux x86_64 OS/CPU・ランタイム要件文書と Python 標準ライブラリのみの `.tar.gz` ビルダー（POSIX `sh` の `install.sh` / `uninstall.sh` を内蔵）。
- 検証:
  - `/usr/bin/python3 -I scripts/package-linux.py --version 0.1.0 --output /tmp/test-rs5250-0.1.0.tar.gz` → exit 0 (`payload_count=18`, `archive_entry_count=20`)
  - 展開後 `sh -n install.sh` / `sh -n uninstall.sh` → exit 0
  - `sh install.sh --prefix /tmp/test-rs5250-prefix` → exit 0、導入先 `sha256sum -c MANIFEST.sha256` → exit 0
  - `sh /tmp/test-rs5250-prefix/uninstall.sh --prefix /tmp/test-rs5250-prefix` → exit 0、`/tmp/test-rs5250-prefix` 完全削除確認
  - 独立 `taskcheck` round 1 (5件) / round 2 (2件) の全指摘を修正済み。

## T2 (`scripts/linux-distribution-smoke.py`)
- 対象: Linux x86_64 配布物のクリーン環境新規導入・初回起動（`ts5250-server` + 合成 TN5250 接続・`Enter` `0xF1` 往復、`ts5250-desktop` on Xvfb `:98`）・削除（`--state-dir` 保全）および v1→v2 更新・失敗 3 経路（改ざん / `0555` prefix / `0555` bin ロールバック）・再起動後の全製品データ保全の結合検証。
- 検証:
  - `DISPLAY=:98 /usr/bin/python3 scripts/linux-distribution-smoke.py` → exit 0 (`clean_install` + `upgrade` 全項目 `true`, `persisted_data_verified`: `account`, `system`, `session`, `appearance`, `encrypted_macro`)
  - `DISPLAY=:98 aidev smoke` → exit 0 (19/19 pass)
  - 独立 `cross` taskcheck (3件) の全指摘を修正し、`linux-distribution-smoke.py` 再実行で exit 0 確認済み。
- 未検証範囲: Windows 配布物 (`T14.install-windows`, `T14.update-windows`)、macOS 配布範囲 (`T14.macos`)、実 IBM i ホスト、OS IME、`.deb`/`.rpm` 署名。

## T3 (独立最終レビュー・進捗台帳更新)
- 独立最終レビュー: APPROVED (`MUST 0 / SHOULD 0 / NIT 2`)
- スナップショット保存: `docs/migration/snapshots/before-20261212-distribution-linux.json`
- 受入追加経路: `T14.install-linux` (`1/5`), `T14.update-linux` (`1/5`)
- 台帳検証: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
