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
