# 設計: GitHub Actions macOS 環境でのビルド・配信・導入検証

## 1. 方針と設計判断
- 既存の POSIX 配布基盤 `scripts/package-linux.py` の `install.sh` テンプレートへ `sha256sum` / `shasum -a 256` の自動選択を追加し、macOS でも重複実装なしで再配置可能な `.tar.gz`（`install.sh`, `bin/ts5250-server`, `bin/ts5250-desktop`, `share/web/*`, `VERSION`, `MANIFEST.sha256`, `RUNTIME-REQUIREMENTS.md`, `uninstall.sh`）を生成する。
- GitHub Actions ワークフロー `.github/workflows/macos-ci.yml` を `runs-on: macos-latest`（Apple Silicon arm64）で新設し、`push`（`main`・`feature/native-macos-ci`）と `workflow_dispatch` で実行する。
- macOS 専用検証スクリプト `scripts/macos-ci-smoke.py`（Python 3 標準ライブラリのみ）で、Node 無し PATH での `ts5250-server` 起動・`/healthz`・`ui/dist` 配信・認証/設定保存・合成 5250 接続/入力/切断・配布アーカイブ導入/更新（データ保持）/改ざんアーカイブ拒否（保全）/削除を一括検証する。
- 実機不在による未検証範囲（GUI WebView 操作・OS IME・OS 印刷・Apple 公証/`.dmg` 署名・`x86_64`・実 IBM i ホスト接続）は `docs/reference/macos-distribution.md` と `docs/migration/progress.json` に明記し、`T14.macos`（配布・導入・更新・データ保全）と `T5.macos-scope`（GUI 操作を含むため `remaining` / `unverified` を維持）を明確に区別する。

## 2. コンポーネント設計
1. **`scripts/package-linux.py`（POSIX 共通化最小修正）**
   - `install.sh` テンプレート内の `sha256sum -c MANIFEST.sha256` 呼び出しを、`sha256sum` 不在時に `shasum -a 256 -c MANIFEST.sha256` へフォールバックするヘルパー関数 `verify_sha256()` へ置換する。Linux の挙動は不変。
2. **`scripts/macos-ci-smoke.py`**
   - 入力: `--server`（既定 `target/debug/ts5250-server`）, `--desktop`（既定 `target/debug/ts5250-desktop`）, `--web-root`（既定 `ui/dist`）。引数なしで標準ビルド成果物を検証できる。
   - 手順 1（パッケージ生成）: `scripts/package-linux.py` で v1（`0.1.0-macos`）と v2（`0.2.0-macos`）の `.tar.gz` を生成。
   - 手順 2（新規導入・Node 無し起動・配信・合成 5250）: 一時 prefix へ `install.sh --prefix <prefix>` で導入。Node 無し PATH で `<prefix>/bin/ts5250-server --web-root <prefix>/share/web --state-dir <state> --accounts` を起動し、`account-init`、ログイン、`/healthz`、`/`（`id="app"` と `/assets/*` 配信）、`PUT /api/settings`、合成ループバック 5250 ピアへの接続・`commit_draft` Enter 入力・AID 検証・切断・ログアウト・正常終了を確認。
   - 手順 3（更新とデータ保全）: v2 アーカイブで同 prefix へ上書き導入し、`VERSION` が `0.2.0-macos` に更新され、`--state-dir` のアカウントと設定がそのまま再ログイン・読込できることを確認。
   - 手順 4（改ざんアーカイブでの保全）: v2 展開物の `share/web/index.html` を 1 バイト改ざんして `install.sh` が非ゼロ終了し、既存 prefix と `--state-dir` が無傷であることを確認。
   - 手順 5（アンインストールとデータ保全）: `<prefix>/uninstall.sh` で prefix 配下の配布物のみ削除され、`--state-dir` が残ることを確認。
3. **`.github/workflows/macos-ci.yml`**
   - `runs-on: macos-latest`（arm64）、`Swatinem/rust-cache@v2`、Rust `1.100.0`（`rust-toolchain.toml` 準拠）、`oven-sh/setup-bun@v2`（Bun 1.4.5）。
   - ステップ:
     1. `bun install --frozen-lockfile --cwd ui` → Node 無し PATH で `bun ui/build.ts` + `bun test ui/test/`
     2. `cargo build -p ts5250-server -p ts5250-desktop --locked`
     3. `cargo test -p ts5250-server --test server built_vue_shaped_static_assets_are_served_with_healthz --locked`
     4. `python3 scripts/macos-ci-smoke.py`
4. **`docs/reference/macos-distribution.md` と `docs/migration/progress.json`**
   - 対象 OS/CPU（macOS arm64 / `macos-latest`）、実行時要件（Node.js 不要）、配布・導入・更新手順、対象外・未検証範囲を文書化。
   - 実 CI 実行成功後に実行 ID・ログ参照を `task-results.md` / `test-result.md` へ記録し、スナップショット `docs/migration/snapshots/before-20261217-macos-ci.json` を保存のうえ `T14.macos` を `accepted` へ更新（`T5.macos-scope` は `remaining` / `unverified` のまま CI 実測と GUI/IME/印刷対象外を記録）。`python3 scripts/migration-progress.py --write && python3 scripts/migration-progress.py --check && python3 -I scripts/tests/test_migration_progress.py` および Linux `aidev smoke` の非退行を確認する。

## 受け入れ基準との対応
| AC | 対応する設計箇所 |
|---|---|
| AC1 | §2-3（`.github/workflows/macos-ci.yml`）, §2-4（`docs/reference/macos-distribution.md`） |
| AC2 | §2-3（Bun `ui/dist` ビルド・`bun test`・Rust ビルド・`server` 試験） |
| AC3 | §2-1（`package-linux.py` macOS `shasum` 対応）, §2-2（`scripts/macos-ci-smoke.py`） |
| AC4 | §2-4（実 CI 結果に基づく `progress.json` 更新・整合検査・Linux `aidev smoke` 回帰確認） |
