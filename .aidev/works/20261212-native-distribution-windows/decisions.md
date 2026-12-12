# Decisions — `20261212-native-distribution-windows`

## D1: Windows 配布形式は再配置可能 `.zip` + 標準 PowerShell (`install.ps1` / `uninstall.ps1`)
- Linux 版（`.tar.gz` + POSIX `sh`）と同一の配置構造・3 段階 fail-closed 更新設計（マニフェスト検証 → ステージング → バックアップ/切替え/ロールバック）を採用する。
- Windows 標準の `powershell.exe`（5.1+）組み込みコマンドレットのみで動作させ、Python や Node.js、外部モジュールを導入環境に要求しない。

## D2: Step 3 切替え途中ロールバック試験は Windows ファイル共有ロックで再現
- Windows では `open("bin\\ts5250-server.exe", "rb")`（`FILE_SHARE_DELETE` なし）が実行中バイナリと同一の `Move-Item` 失敗を引き起こす。これにより、先行切替え済み項目（`VERSION`, `MANIFEST.sha256`, `share\web` 等）を含む実戦的な途中失敗と完全ロールバックを管理者権限なしで決定論的に検証する。
