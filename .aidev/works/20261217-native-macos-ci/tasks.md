# タスク: GitHub Actions macOS 環境でのビルド・配信・導入検証

## テスト方針
- `scripts/package-linux.py` 変更の Linux 非退行をローカルで確認し、macOS 実環境は GitHub Actions `macos-latest`（arm64）の実際のワークフロー実行で検証する。
- 秘密・資格情報・実機識別子を記録しない。

## タスク一覧

- [x] T1: `scripts/package-linux.py` の `shasum` フォールバック対応、`scripts/macos-ci-smoke.py`、`docs/reference/macos-distribution.md`、`.github/workflows/macos-ci.yml` を実装
  - 対象: `scripts/package-linux.py`, `scripts/macos-ci-smoke.py`, `docs/reference/macos-distribution.md`, `.github/workflows/macos-ci.yml`
  - 壊れ得る操作: Linux 配布アーカイブの `install.sh` SHA-256 検証、macOS でのビルド・起動・配布検証
  - 検証: ローカル Linux で `python3 scripts/macos-ci-smoke.py`（Linux 互換確認）と `python3 -m py_compile scripts/package-linux.py scripts/macos-ci-smoke.py`
  AC: AC1, AC2, AC3

- [x] T2: `feature/native-macos-ci` を push し、GitHub Actions `macos-latest` 実実行で AC2・AC3 の全通過を確認（macOS 固有のビルド・テスト失敗があれば最小修正）
  - 対象: `.github/workflows/macos-ci.yml`, `scripts/macos-ci-smoke.py`（必要なら macOS 固有ビルド修正）
  - 壊れ得る操作: macOS arm64 での Vue ビルド・Rust ビルド・サーバー起動・配布導入/更新/削除
  - 検証: `gh run list` / `gh run watch` で `macos-latest` 実実行 `conclusion == success` を確認し、実行 ID と結果を `task-results.md` へ記録
  AC: AC2, AC3

- [x] T3: 実 CI 結果に基づき進捗台帳を更新し、整合検査と Linux `aidev smoke` 非退行を確認
  - 対象: `docs/migration/{progress.json,progress.md,snapshots/before-20261217-macos-ci.json}`
  - 壊れ得る操作: 進捗台帳の整合・Linux 既存 smoke
  - 検証: `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py`、`env -u WAYLAND_DISPLAY DISPLAY=:98 GDK_BACKEND=x11 aidev smoke`
  AC: AC4
