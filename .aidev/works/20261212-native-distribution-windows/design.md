# Design — `20261212-native-distribution-windows`

## 1. 配布要件文書（`docs/reference/windows-distribution.md`）(AC1)
- 対象 OS / CPU: Windows 10/11（`x86_64-pc-windows-msvc`）
- 実行時ランタイム要件と Node.js 非依存境界:
  - 製品起動・導入・更新・削除のいずれにも Node.js は不要。フロントエンド（既存 Vue 再利用資産 `ui/dist/`）のビルド時ツールは製品実行環境と分離。
  - `ts5250-server.exe`: Windows 標準 Win32 DLL（`KERNEL32.dll`, `WS2_32.dll`, `BCRYPT.dll`, `ADVAPI32.dll`, `NTDSAPI` 等不要・`rustls` 内蔵）と UCRT/VCRUNTIME のみで動作。WebView2・OpenSSL・Node.js 不要。
  - `ts5250-desktop.exe`: 上記に加え Microsoft Edge WebView2 Runtime（Evergreen）および Windows デスクトップ環境が必要。Node.js 不要。
  - `install.ps1` / `uninstall.ps1`: Windows 標準 PowerShell（`powershell.exe` 5.1+）の組み込みコマンドレットのみで動作（Python・Node.js・外部モジュール不要）。
- 配置境界:
  - 導入先（`-Prefix <abs-dir>`）: `bin\ts5250-server.exe`, `bin\ts5250-desktop.exe`, `share\web\*`, `VERSION`, `MANIFEST.sha256`, `RUNTIME-REQUIREMENTS.md`, `uninstall.ps1` のみを管理。
  - 保存データ領域（`--state-dir <dir>`）: 認証アカウント・システム定義・セッション定義・外観設定・暗号化マクロ等を保存。`install.ps1` / `uninstall.ps1` は一切参照・変更・削除しない。

## 2. 配布パッケージャと導入・更新・削除スクリプト（`scripts/package-windows.py`）(AC2)
- Python 3 標準ライブラリのみ（`zipfile`, `hashlib`, `pathlib`, `argparse`, `json`）で `rs5250-<version>-windows-x86_64.zip` を生成する（原子的テンポラリ書出し + `os.replace`）。
- 必須入力の検証: `version` 形式、`--server-bin`・`--desktop-bin`・`--requirements-doc` が通常ファイル（非シンボリックリンク）、`--web-root` が `index.html` を含みシンボリックリンクや危険パスを含まないこと。
- アーカイブ構成（トップディレクトリ `rs5250-<version>-windows-x86_64/`）:
  - ペイロード（`MANIFEST.sha256` 対象）: `bin/ts5250-server.exe`, `bin/ts5250-desktop.exe`, `share/web/...`, `VERSION`, `RUNTIME-REQUIREMENTS.md`, `uninstall.ps1`
  - 追加同梱: `MANIFEST.sha256`（`<64hex>  <posix-rel-path>` LF 形式）、`install.ps1`
- `install.ps1` の 3 段階 fail-closed 動作:
  - 引数検証: `-Prefix` がルート付き絶対パス（`[System.IO.Path]::IsPathRooted`）かつドライブ直下（`C:\` 等）でないこと。
  - **Step 1（展開元検証）**: `MANIFEST.sha256` の全行を検査（空行禁止、64 桁 hex、相対パス安全性、`..`/先頭`/`/`\`禁止、許可リスト `bin/ts5250-server.exe`, `bin/ts5250-desktop.exe`, `share/web/*`, `VERSION`, `RUNTIME-REQUIREMENTS.md`, `uninstall.ps1`、必須 6 項目の存在確認）し、`Get-FileHash -Algorithm SHA256` で全ファイル一致を確認。失敗時は `-Prefix` へ一切触れず終了コード 1。
  - **Step 2（ステージング）**: `-Prefix` 作成および `$Prefix\.rs5250-stage.$PID` への全ペイロード + `MANIFEST.sha256` コピー。書込み不可やコピー失敗時はステージングのみ除去して終了コード 1（既存導入を破壊しない）。
  - **Step 3（バックアップ・切替え・ロールバック）**: `$Prefix\.rs5250-backup.$PID` を作成し、`VERSION`, `RUNTIME-REQUIREMENTS.md`, `MANIFEST.sha256`, `uninstall.ps1`, `share\web`, `bin\ts5250-server.exe`, `bin\ts5250-desktop.exe` の順に既存をバックアップへ退避してステージングから切替える。切替え完了後に `$Prefix\MANIFEST.sha256` の全ファイル SHA-256 を再検証する。いずれかで例外が発生した場合は `Invoke-Rollback` でバックアップ済み項目を復元し、新規追加項目と一時ディレクトリを削除して終了コード 1。成功時は一時ディレクトリを削除して終了コード 0。
- `uninstall.ps1`:
  - `-Prefix` 配下の `MANIFEST.sha256` を Step 1 と同等の許可リスト・安全性規則で全行検証したうえで、マニフェスト記載ファイルと `MANIFEST.sha256` 本体のみを削除する。
  - 深い順に空ディレクトリのみを削除し、無関係ファイルや `--state-dir` を一切削除しない。

## 3. native Windows 結合検証スクリプト（`scripts/windows-distribution-smoke.py`）(AC3, AC4)
- native Windows Python（`C:\Windows\py.exe -3 -I`）から直接実行する（WSL kill relay 不使用）。
- 引数: `--target-dir <win-target-dir>`（既定 `Path(tempfile.gettempdir()) / "rs5250-win-target"`、すなわち `%TEMP%\rs5250-win-target`）で `debug\ts5250-server.exe` と `debug\ts5250-desktop.exe` を参照。
- 実行シナリオ:
  1. **パッケージ生成**: Node なし PATH（`C:\Windows\System32;C:\Windows`）で `scripts/package-windows.py` により `v0.1.0` と `v0.1.1` の `.zip` を生成し、`node_modules` や `node.exe` が含まれないことを検査して展開。
  2. **クリーン導入・初回起動・ホスト接続・端末入力・切断・デスクトップ起動・削除 (AC3)**:
     - 一時領域に `clean-prefix` と `clean-state` を分離作成。
     - Node なし PATH で `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File install.ps1 -Prefix <clean-prefix>` を実行し、全ペイロードの SHA-256 を検証。
     - Node なし PATH で導入済み `ts5250-server.exe account-init` により初期管理者アカウントを作成し、`--accounts` で起動して `/healthz`, `/` (`<div id="app">`), `POST /api/access/sessions` ログイン、`GET/PUT /api/settings?scope=shared`、システム/セッション登録、`POST /api/terminals` 接続、初期画面 `'A'` 受信、`POST /api/terminals/{handle}/input` (Enter `0xF1`), ホスト側 `0xF1` 受信と応答画面 `'B'` 更新、`DELETE /api/terminals/{handle}` による明示切断、サーバー停止を確認。
     - Node なし PATH で導入済み `ts5250-desktop.exe --web-root <prefix>\share\web --state-dir <clean-state> --smoke-test --smoke-close` を起動し、`window-ready` と `vue-ready` (`vue: true`, `health: true`) および終了コード 0 を確認。
     - `uninstall.ps1 -Prefix <clean-prefix>` で `clean-prefix` が完全除去され、`clean-state` のファイル群がバイト単位で不変であることを確認。
  3. **更新・終了・再起動後のデータ保全と 3 種の失敗時保全 (AC4)**:
     - `upd-prefix` / `upd-state` へ `v0.1.0` を導入し、導入済み `ts5250-server.exe account-init` で初期管理者を作成。
     - `--accounts` + `TS5250_STATE_KEY` で起動し、ログイン・システム/セッション設定・外観設定・暗号化マクロを保存して停止。`upd-prefix` と `upd-state` の全ファイル SHA-256 スナップショットを取得。
     - **失敗 1（Step 1 改ざん）**: 展開済み `v0.1.1` の `share\web\index.html` を改ざんして `install.ps1` 実行 → 非ゼロ終了、`upd-prefix` / `upd-state` 不変。
     - **失敗 2（Step 2 書込み不可）**: `icacls <upd-prefix> /deny "$env:USERNAME:(W,AD,WD)"` で書込み拒否して `install.ps1` 実行（`finally` で `/remove:d` 復元）→ 非ゼロ終了、`upd-prefix` / `upd-state` 不変。
     - **失敗 3（Step 3 切替え途中ロールバック）**: `upd-prefix\bin\ts5250-server.exe` を Python `open(..., "rb")` で開いたまま（`FILE_SHARE_DELETE` なし）`install.ps1` 実行 → 先行項目切替え後の `bin\ts5250-server.exe` 切替えで失敗しロールバック発動、非ゼロ終了、`.rs5250-*` 残骸なし、`upd-prefix` / `upd-state` がバイト単位で完全復元。
     - **失敗後の既存版再起動検証**: 3 種の失敗経路を通過した直後に、既存の `v0.1.0` `ts5250-server.exe` を再起動してログイン・システム/セッション・外観設定・暗号化マクロがすべて正常に利用できることを確認して停止。
     - **正常更新 v0.1.0 → v0.1.1**: `install.ps1` 成功、`VERSION == "0.1.1\n"`、マニフェスト全件一致、`.rs5250-*` 残骸なし、`upd-state` 不変。
     - **更新後の再起動データ検証**: `v0.1.1` の `ts5250-server.exe` を再起動し、ログイン・システム/セッション・外観設定・暗号化マクロがすべて保持されていることを確認。

## 4. 証跡記録・独立最終レビュー・台帳更新 (AC5)
- 実行コマンド・対象 HEAD・Windows `ts5250-server.exe` / `ts5250-desktop.exe` の SHA-256・終了結果・未確認範囲を `task-results.md` および `test-result.md` に記録する。
- 独立最終レビュー承認後に前回スナップショット `docs/migration/snapshots/before-20261212-distribution-windows.json` を保存し、`docs/migration/progress.json` の `T14.install-windows` と `T14.update-windows` を `accepted` に更新し、`migration-progress.py --write`/`--check` と `test_migration_progress.py` を通過させる。

## 5. 要件（AC）との対応
- AC1 → 1 節（`docs/reference/windows-distribution.md`）
- AC2 → 2 節（`scripts/package-windows.py`, `install.ps1`, `uninstall.ps1`）
- AC3 → 3 節 1・2 項（クリーン導入・Node なしサーバー/TN5250・デスクトップ・削除）
- AC4 → 3 節 3 項（v0.1.0→v0.1.1 更新・3 種失敗保全・再起動後データ確認）
- AC5 → 4 節（証跡・独立最終レビュー・スナップショット・`progress.json` 更新）
