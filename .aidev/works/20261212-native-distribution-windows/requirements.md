# Requirements — `20261212-native-distribution-windows`

## 目的
移行進捗台帳（`docs/migration/progress.json`）における Windows x86_64 配布経路 `T14.install-windows` および `T14.update-windows` について、Node.js 実行依存を持たない再配置可能な Windows 配布アーカイブ（`.zip`）・PowerShell 導入/更新/削除スクリプト・結合検証スクリプトを整備し、native Windows x86_64 MSVC 環境でのクリーン導入・初回起動・ホスト接続・端末入力・削除、および更新・終了・再起動・失敗時の新規製品データ保全を受け入れられる状態にする。

## 対象範囲
- 対象経路: `T14.install-windows`（重み `1/5`）、`T14.update-windows`（重み `1/5`）
- 対象 OS / アーキテクチャ: Windows x86_64 MSVC（`x86_64-pc-windows-msvc`）
- 新規作成・更新対象:
  - `docs/reference/windows-distribution.md`
  - `scripts/package-windows.py`（Python 3 標準ライブラリのみ、Node.js 不使用）
  - `scripts/windows-distribution-smoke.py`（native Windows Python `py -3 -I` 実行）
  - `docs/migration/progress.json`, `docs/migration/progress.md`, `docs/migration/snapshots/before-20261212-distribution-windows.json`
- 対象外:
  - macOS 配布範囲（`T14.macos`）
  - MSI / MSIX インストーラー署名・SmartScreen 配布署名
  - 実 IBM i ホスト接続・OS IME 入力
  - 旧 Node.js 版データからの移行・互換処理

## 受け入れ基準（AC）

- [ ] AC1: （OS/CPU・ランタイム要件・配置境界の明文化）`docs/reference/windows-distribution.md` に Windows x86_64 の対象 OS/CPU、実行時ランタイム要件（`ts5250-server.exe` の最小依存、`ts5250-desktop.exe` の WebView2 Runtime 要件、Node.js 実行依存なし、`install.ps1` / `uninstall.ps1` の Windows PowerShell 標準コマンドレットのみ要件）、および導入先（`-Prefix`）と保存データ領域（`--state-dir`）の分離境界が明記されていること。
- [ ] AC2: （配布アーカイブ生成と fail-closed 導入・更新・削除）`scripts/package-windows.py` が Python 3 標準ライブラリのみでビルド済み `ts5250-server.exe`・`ts5250-desktop.exe`・既存 Vue ビルド資産（`ui/dist/`）・`VERSION`・`MANIFEST.sha256`・`RUNTIME-REQUIREMENTS.md`・`install.ps1`・`uninstall.ps1` を収めた `.zip` を生成できること。`install.ps1` は `-Prefix` へ触れる前に `MANIFEST.sha256` を全件検証して改ざん・欠落時に非ゼロ終了し、更新時はステージングとバックアップを用いて切替え、途中失敗時は直前版へロールバックして非ゼロ終了すること。`uninstall.ps1` は `MANIFEST.sha256` に記録されたファイルとマニフェスト本体のみを除去し、`--state-dir` に触れないこと。
- [ ] AC3: （クリーン導入・Node なし初回起動・ホスト接続・端末入力・削除）native Windows Python（`py -3 -I`）で実行する `scripts/windows-distribution-smoke.py` により、リポジトリ外のクリーンな一時 `-Prefix` へ `.zip` を展開・導入し、Node なし PATH（`C:\Windows\System32;C:\Windows`）で導入済み `ts5250-server.exe` を起動して初期アカウント作成・ログイン・システム登録・合成 TN5250 ホストへの接続・端末入力（Enter `0xF1` 往復）・切断・停止を完了し、さらに導入済み `ts5250-desktop.exe` の起動・終了と、`uninstall.ps1` によるクリーン削除および `--state-dir` 保全を確認すること。
- [ ] AC4: （更新・終了・再起動後のデータ保全と失敗時保全）`scripts/windows-distribution-smoke.py` により、`v0.1.0` 導入環境で作成した新規製品データ（アカウント・システム設定）が `v0.1.1` への更新・終了・再起動後も保持されることを確認し、加えて (1) `MANIFEST.sha256` 改ざんによる更新前失敗、(2) 導入先ステージング不可による更新中失敗、(3) 切替え途中失敗時のロールバックの 3 経路で、既存導入版と `--state-dir` データが破壊されず再起動後も利用できることを確認すること。
- [ ] AC5: （証跡・独立最終レビュー・台帳更新）対象 HEAD・配布バイナリの SHA-256・検証コマンド・終了結果・未確認範囲を `task-results.md` および `test-result.md` に記録し（秘密・実機本文を含めない）、独立最終レビュー承認後に前回スナップショットを保存して `docs/migration/progress.json` の `T14.install-windows` と `T14.update-windows` を受入済みへ更新し、`migration-progress.py --write` / `--check` および `test_migration_progress.py` を通過させること。
