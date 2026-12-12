# Decisions — `20261212-native-sql-workflow-plan-windows`

- **D1: Windows NTFS 専用 `--target-dir` の採用**
  - Linux `target/` との混在・9P/Plan9 ファイルシステム越しのリンク遅延を防ぐため、Windows MSVC ビルドは `C:\Users\makku\AppData\Local\Temp\rs5250-win-target` へ統一する。
- **D2: native Windows Python 直接実行**
  - `AGENTS.md` の規約に従い、Windows 版 `hostserver_database_probe.exe` は WSL Python 経由ではなく native Windows Python（`py -3 -I`）から直接管理・実行する。
