# テスト結果: 20261217-native-macos-ci

## 対象 HEAD と検証範囲
- 作業ブランチ: `feature/native-macos-ci`（コード変更 commit `d055e8c2a69ba0f3a5517ab7d7930ce8d9a92140`）
- 対象 AC: AC1（macOS CI ワークフロー・文書・配布スクリプト）・AC2（macOS arm64 でのビルド/テスト/Vue配信/合成5250）・AC3（配布導入/更新/改ざん拒否/削除のデータ保全）・AC4（進捗台帳整合と Linux 非退行）

## 実実行結果
1. **GitHub Actions `macos-latest`（arm64）実実行**:
   - Run ID: `50171263579`（Job `macos-arm64` ID `154729325631`, commit `d055e8c2a69ba0f3a5517ab7d7930ce8d9a92140`）
   - 終了結果: `conclusion == success`（6m27s）
   - Vue ビルド（`env PATH=/no-node-runtime bun ui/build.ts`）＋ `bun test ui/test/`: `57 pass`
   - Rust ビルド（`cargo build -p ts5250-server -p ts5250-desktop --locked`）: PASS
   - `cargo test -p ts5250-server --test server built_vue_shaped_static_assets_are_served_with_healthz --locked`: `1 passed`
   - `cargo test -p ts5250-server --test server symlinks_and_special_files_are_rejected_in_permitted_trees --locked`: `1 passed`
   - `python3 scripts/macos-ci-smoke.py`: `{"platform": "darwin", "no_node_path": true, "package_v1_v2": true, "fresh_install": true, "vue_dist_served": true, "synthetic_5250_connect_input_close": true, "upgrade_preserves_state": true, "tampered_archive_rejected": true, "uninstall_preserves_state": true}`
2. **Linux 非退行確認**:
   - `cargo test -p ts5250-server --test server built_vue_shaped_static_assets_are_served_with_healthz --offline --locked`: `1 passed`
   - `cargo test -p ts5250-server --test server symlinks_and_special_files_are_rejected_in_permitted_trees --offline --locked`: `1 passed`
   - `env -u WAYLAND_DISPLAY DISPLAY=:98 GDK_BACKEND=x11 aidev smoke`: `smoke: pass (exit 0, 19 本)`
3. **進捗台帳整合確認**:
   - `python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check`: `OK 98.3% / full 85.7%`（`T14.macos` 受入、`T5.macos-scope` は `remaining` / `unverified` 維持）
   - `python3 -I scripts/tests/test_migration_progress.py`: `12/12 OK`

## 対象外・未検証の境界
- 実 macOS GUI WebView 操作、OS IME、OS 印刷、Apple 公証 / `.dmg`、`x86_64`、実 IBM i ホスト接続は対象外。
