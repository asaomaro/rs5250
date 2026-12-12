# Tasks: 20261212-native-distribution-linux

## 方針・順序
T1（`docs/reference/linux-distribution.md` と `scripts/package-linux.py`（POSIX `sh` の `install.sh` / `uninstall.sh` 同梱）の実装 + 配布物生成・契約確認 + T1 独立 `taskcheck`）、T2（`scripts/linux-distribution-smoke.py` の実装・実行 + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検）、T3（独立最終 `review` 後に前回スナップショット保存と `T14.install-linux` / `T14.update-linux` 進捗台帳更新）の 3 タスクで直列に実装・検証・commit/push する。

## 実装タスク
- [x] T1: Linux x86_64 配布要件文書 (`docs/reference/linux-distribution.md`) とアーカイブ生成・POSIX `sh` 導入/削除スクリプト (`scripts/package-linux.py`) を実装し、`.tar.gz` 生成・構造/SHA-256 検査・`install.sh`/`uninstall.sh` 契約確認・T1 独立 `taskcheck` を完了する。
      対象: `docs/reference/linux-distribution.md`, `scripts/package-linux.py`
      依存: なし
      AC: AC1, AC2, AC3, AC4
- [ ] T2: クリーン環境結合検証 (`scripts/linux-distribution-smoke.py`) を実装し、`DISPLAY=:98 /usr/bin/python3 scripts/linux-distribution-smoke.py`・`DISPLAY=:98 aidev smoke`・独立 `cross` 点検を完了する。
      対象: `scripts/linux-distribution-smoke.py`
      依存: T1
      AC: AC2, AC3, AC4, AC5
- [ ] T3: 独立最終 `review` を完了したうえで、`docs/migration/policy.md` に従い前回スナップショットを保存して `docs/migration/progress.json` の `T14.install-linux` および `T14.update-linux` を受入済みへ更新し、`migration-progress.py --write` / `--check` と `test_migration_progress.py` を通過させる。
      対象: `docs/migration/snapshots/before-20261212-distribution-linux.json`, `docs/migration/progress.json`, `docs/migration/progress.md`
      依存: T2
      AC: AC5

## 変更と検証の対応
- T1: `python3 scripts/package-linux.py` による `.tar.gz` 生成・構造/SHA-256 検査 + T1 独立 `taskcheck`
- T2: `DISPLAY=:98 /usr/bin/python3 scripts/linux-distribution-smoke.py` + `DISPLAY=:98 aidev smoke` + 独立 `cross` 点検
- T3: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`
