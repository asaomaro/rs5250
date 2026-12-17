# 要件: GitHub Actions macOS 環境でのビルド・配信・導入検証（ts5250 同等 CI 範囲）

## 背景 / 課題
2026-12-17 の利用者指示（原文: 「Bで。」「公開リポジトリに変更して続行」）に基づき、リポジトリを Public 化したうえで、移行元 `../ts5250` の GitHub Actions `macos-latest` CI と同等の範囲（ビルド・サーバー起動・既存 Vue 画面配信・配布パッケージの導入/更新/データ保全）を macOS（arm64）環境で自動検証する。実機 macOS が存在しないため、GUI の端末操作・OS IME・OS 印刷は対象外と明記する。charter は未設置。

## 目的 / ゴール
GitHub Actions の `macos-latest`（Apple Silicon arm64）上で、Rust 製品（`ts5250-server` / `ts5250-desktop`）と既存 Vue（`ui/dist`）のビルド、Node 無し起動・画面配信・API 動作、および配布アーカイブの導入・更新・データ保全が継続的に検証できる状態。

## ユーザーストーリー
- US1: 開発者・利用者として、macOS arm64 向けに製品がビルドでき、Node なしで起動して既存 Vue 画面を配信できることを CI で確認したい。なぜなら実機がない環境でも macOS でのビルド破損や起動不能を検知できるから。（AC1, AC2, AC3）
- US2: macOS 利用者として、配布アーカイブからの新規導入・更新・アンインストールで設定データが保全され、破損アーカイブで既存環境が壊れないことを確認したい。なぜなら安全に導入・更新できる根拠が必要だから。（AC3, AC4）

## スコープ
### 対象
- GitHub Actions ワークフロー（`.github/workflows/macos-ci.yml`：`push` / `workflow_dispatch`、`macos-latest` arm64）
- Bun による Node 無し `ui/dist` ビルドと `bun test ui/test/`
- Rust workspace（`ts5250-server`, `ts5250-desktop`）の macOS ビルドとサーバー契約試験
- macOS での Node 無し PATH サーバー起動・`/healthz`・`ui/dist` 配信・設定保存・合成 5250 接続/入力/切断・正常終了の自動検証（`scripts/macos-ci-smoke.py`）
- macOS 配布アーカイブの作成・新規導入・更新（データ保持）・破損アーカイブ拒否（保全）・アンインストールの検証と参照文書（`docs/reference/macos-distribution.md`）
- 実 CI 実行結果に基づく進捗台帳（`docs/migration/progress.json`）の更新（`T14.macos` 受入判定、および `T5.macos-scope` への CI 実測と GUI/IME/印刷未検証の明記）

### 対象外
- 実機 macOS での GUI WebView 操作、OS IME 打鍵、OS 印刷、Apple 公証（notarization）・`.dmg` 署名
- macOS x86_64（Intel Mac）固有のビルド・検証（`macos-latest` arm64 を対象とする）
- 実 IBM i ホスト接続

## 機能要件
- GitHub Actions `macos-latest` 上で Rust workspace と `ui/dist` をビルドし、Node 無し PATH で `ts5250-server` が起動して `ui/dist` を配信し、合成 5250 接続・入力・切断・終了まで完了する
- macOS 配布アーカイブ（`bin/ts5250-server`, `bin/ts5250-desktop`, `share/web/*`, `VERSION`, `RUNTIME-REQUIREMENTS.md`, `install.sh`, `uninstall.sh`）を生成し、新規導入・更新時のデータ保全・改ざんアーカイブでの保全・削除を検証する
- 実機不在による未検証範囲（GUI 操作・OS IME・OS 印刷）を文書と進捗台帳に明記し、サーバー/CI の合格を GUI 受入へ読み替えない

## 非機能要件 / 制約
- 製品起動に Node.js を使用しない（Vue ビルドも Bun を使用）
- 秘密・資格情報・実機識別子を記録しない
- 検証は変更範囲に合わせ、Linux の既存 `aidev smoke` に退行がないことも確認する

## 完了条件 (受け入れ基準)
- [ ] AC1: `.github/workflows/macos-ci.yml` と `docs/reference/macos-distribution.md` で macOS 対象環境（`macos-latest` / arm64）と対象外範囲（GUI 操作・IME・印刷・Apple 公証/`.dmg` 署名・`x86_64`・実 IBM i ホスト接続）が明記されている
- [ ] AC2: GitHub Actions `macos-latest` の実実行で、Bun による `ui/dist` ビルド・`bun test ui/test/`・Rust ビルド（`ts5250-server` / `ts5250-desktop`）・`ts5250-server` 契約試験が成功する
- [ ] AC3: GitHub Actions `macos-latest` の実実行で、`scripts/macos-ci-smoke.py` が Node 無し PATH でのサーバー起動・`ui/dist` 配信・設定保存・合成 5250 接続/入力/切断・配布アーカイブ導入/更新/改ざん拒否/削除を全通過する
- [ ] AC4: 実 CI 実行 ID とログを根拠に `docs/migration/progress.json` を更新し（`T14.macos` の受入と `T5.macos-scope` の未検証境界の明記）、`migration-progress.py --check` と `test_migration_progress.py` と Linux `aidev smoke` が通過する

## 未確定事項 / 確認したいこと
- `macos-latest` 上で `ts5250-desktop`（Tauri macOS ビルド）や `ts5250-server` に macOS 固有のコンパイルエラーが出ないかを実 CI 実行で確認し、エラーがあれば最小修正する
