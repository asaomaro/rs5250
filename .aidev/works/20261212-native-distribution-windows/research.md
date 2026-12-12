# Research — `20261212-native-distribution-windows`

## 1. 既存の Linux 配布設計と資産の再利用
- `docs/reference/linux-distribution.md`、`scripts/package-linux.py`、`scripts/linux-distribution-smoke.py` が Linux x86_64 向け配布パッケージ・fail-closed 導入/更新/削除・結合検証の確立済み基準である。
- Windows 版でも同一の配置構造（`bin/`, `share/web/`, `VERSION`, `MANIFEST.sha256`, `RUNTIME-REQUIREMENTS.md`, `install.ps1`, `uninstall.ps1`）と 3 段階更新（Step 1 マニフェスト検証 → Step 2 ステージング → Step 3 バックアップ/切替え/ロールバック）を採用することで、OS 間の運用・保守性を統一できる。

## 2. Windows x86_64 実行環境・ツールチェーンの実測事実
- native Windows 側に以下が導入済みであることを確認済み:
  - Rust / Cargo MSVC (`C:\Users\makku\.cargo\bin\cargo.exe`, `cargo 1.100.0`, `x86_64-pc-windows-msvc`)
  - native Windows Python (`C:\Windows\py.exe -3`, Python 3.14.0)
  - Windows PowerShell (`C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe`, 標準コマンドレット `Get-FileHash`, `New-Item`, `Copy-Item`, `Move-Item`, `Remove-Item`, `icacls`)
- Windows NTFS 上の専用 target-dir (`C:\Users\makku\AppData\Local\Temp\rs5250-win-target`) を用いることで Linux `target/` と競合せず高速に MSVC ビルド可能。
- Windows で `ts5250-server.exe` をクリーン終了させる際は、POSIX `SIGTERM` の代わりに Windows の `TerminateProcess` ではなく適切な終了経路（または `CTRL_BREAK_EVENT` / `CREATE_NEW_PROCESS_GROUP` による停止、あるいは `ts5250-server` の shutdown ハンドラ）を確認する必要がある。`crates/server` のシグナル処理を確認すると `tokio::signal::ctrl_c()` を使用しているため、Windows では `CREATE_NEW_PROCESS_GROUP` + `CTRL_C_EVENT` または `terminate()` で停止できる（停止後の状態整合性は SQLite/JSON アトミック保存で保全される）。
- Windows のファイルロック特性により、`bin\ts5250-server.exe` を `open(..., "rb")`（`FILE_SHARE_DELETE` なし）で保持した状態で `install.ps1` を実行すると、Step 3 の `bin\ts5250-server.exe` 切替え時に `Move-Item` が確実に失敗し、先行切替え済み項目（`VERSION`, `RUNTIME-REQUIREMENTS.md`, `MANIFEST.sha256`, `uninstall.ps1`, `share\web`）を含む完全ロールバックを管理者権限なしで決定論的に検証できる。
- Step 2 の導入先書込み不可試験は `icacls <prefix> /deny "$env:USERNAME:(W,AD,WD)"` で管理者権限なしに再現・復元（`icacls <prefix> /remove:d "$env:USERNAME"`）できる。

## 3. 既存 Vue ビルド資産と Node.js 非依存境界
- `ui/dist/` の既存 Vue ビルド資産を `share/web/` へ同梱する。製品起動・配布導入・更新・削除のいずれにも Node.js は不要。
- `ts5250-desktop.exe`（Tauri v2 / WebView2）は Windows 標準の Microsoft Edge WebView2 Runtime と Win32 API に依存し、Node.js に依存しない。
