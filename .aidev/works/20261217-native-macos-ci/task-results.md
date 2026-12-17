# タスク結果記録: 20261217-native-macos-ci

## T1: macOS CI ワークフロー・配布文書・配布/起動 smoke 実装
- 変更ファイル:
  - `scripts/package-linux.py`（`install.sh` テンプレートへ `sha256sum` / `shasum -a 256` 自動選択追加）
  - `scripts/macos-ci-smoke.py`（v1/v2 パッケージ生成・新規導入・Node 無し起動・Vue `ui/dist` 配信・合成 5250 接続/入力/切断・v2 更新データ保全・改ざんアーカイブ拒否・アンインストールデータ保全）
  - `docs/reference/macos-distribution.md`（対象 OS/CPU・実行時要件・対象外/未検証範囲明記）
  - `.github/workflows/macos-ci.yml`（`macos-latest` arm64、`push`/`workflow_dispatch`）
- ローカル POSIX 互換検証結果:
  - `python3 -m py_compile scripts/package-linux.py scripts/macos-ci-smoke.py` — PASS
  - `python3 scripts/macos-ci-smoke.py` (Linux) — PASS (`no_node_path`, `package_v1_v2`, `fresh_install`, `vue_dist_served`, `synthetic_5250_connect_input_close`, `upgrade_preserves_state`, `tampered_archive_rejected`, `uninstall_preserves_state` 全 `true`)

## T2: GitHub Actions `macos-latest`（arm64）実実行・macOS 固有不具合修正
- 初回実行（Run `50170188737` / commit `03f9b39`）での検知と修正:
  - Vue ビルド・テスト（57/57）・`ts5250-server` / `ts5250-desktop` ビルドは初回から通過。
  - `built_vue_shaped_static_assets_are_served_with_healthz` が `InvalidAssets` で失敗。原因は macOS の `TempDir`（`/var/folders/...`）に含まれる OS 標準 root symlink（`/var -> private/var`）を `crates/server/src/assets.rs::reject_symlink_components` が拒否していたこと。
  - `crates/server/src/assets.rs` で macOS のみ `read_link` 照合付きで `/var -> private/var`・`/tmp -> private/tmp`・`/etc -> private/etc` の親経路だけを許容し、ユーザー作成 symlink や `web_root` 内 symlink の拒否は維持。併せて `crates/server/src/settings/mod.rs` の macOS 未使用 import 警告を `#[cfg(any(target_os = "linux", target_os = "windows"))]` で整理し、`.github/workflows/macos-ci.yml` に `symlinks_and_special_files_are_rejected_in_permitted_trees` を追加（commit `d055e8c`）。
- 通過した実 CI 証跡:
  - GitHub Actions Run: `50171263579`（Job `macos-arm64` ID `154729325631`, URL: `https://github.com/asaomaro/rs5250/actions/runs/50171263579`, commit `d055e8c2a69ba0f3a5517ab7d7930ce8d9a92140`）
  - 結果: `conclusion == success`（6m27s）
  - Vue ビルド（`PATH=/no-node-runtime bun ui/build.ts`）+ `bun test ui/test/`: `57 pass`
  - Rust ビルド（`cargo build -p ts5250-server -p ts5250-desktop --locked`）: PASS
  - `cargo test -p ts5250-server --test server built_vue_shaped_static_assets_are_served_with_healthz --locked`: `1 passed`
  - `cargo test -p ts5250-server --test server symlinks_and_special_files_are_rejected_in_permitted_trees --locked`: `1 passed`
  - `python3 scripts/macos-ci-smoke.py`: `{"platform": "darwin", "no_node_path": true, "package_v1_v2": true, "fresh_install": true, "vue_dist_served": true, "synthetic_5250_connect_input_close": true, "upgrade_preserves_state": true, "tampered_archive_rejected": true, "uninstall_preserves_state": true}`
- 対象外 / 未検証の境界:
  - 実 macOS GUI WebView 操作、OS IME、OS 印刷、Apple 公証 / `.dmg`、`x86_64`、IBM i 実機接続は対象外（`T5.macos-scope` は引き続き `remaining`）。

## T3: 進捗台帳更新・整合検査・Linux `aidev smoke` 非退行確認
- スナップショット保存: `docs/migration/snapshots/before-20261217-macos-ci.json`
- 台帳更新:
  - `T14.macos`: `accepted`（`remaining_kind: null`、Run `50171263579` と独立最終レビュー `review.md` を証跡として紐付け）
  - `T5.macos-scope`: `remaining` 維持（`remaining_kind: "unverified"`、CI 実測と GUI/IME/印刷の未検証境界を明記）
- 検証結果:
  - `python3 scripts/migration-progress.py --write` — PASS（`docs/migration/progress.md` 更新）
  - `python3 scripts/migration-progress.py --check` — `OK 98.3% / full 85.7%`（96.9% / full 78.6% → 98.3% / full 85.7%、T14 完了）
  - `python3 -I scripts/tests/test_migration_progress.py` — 12/12 PASS
  - `env -u WAYLAND_DISPLAY DISPLAY=:98 GDK_BACKEND=x11 aidev smoke` — 19/19 PASS（exit 0）
