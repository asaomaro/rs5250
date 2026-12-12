# Research — `20261212-native-sql-workflow-plan-windows`

## 調査対象と事実確認

### 1. Windows x86_64 MSVC 実行環境（実測）
- WSL2 ホスト上の Windows x86_64 環境に以下が存在し、`powershell.exe -NoProfile -NonInteractive`（stdin を `/dev/null` へ接続）経由で直接実行できることを確認した:
  - `C:\Users\makku\.cargo\bin\cargo.exe`: `cargo 1.100.0 (3acc79c0c 2026-11-05)`
  - `py.exe -3`: `Python 3.14.0`（native Windows Python）
- `cargo.exe fetch --locked` により `Cargo.lock` の全依存クレートを Windows 側キャッシュへ取得済み。以後のビルド・試験は `--offline --locked` かつ Windows NTFS 上の専用 `--target-dir C:\Users\makku\AppData\Local\Temp\rs5250-win-target` で実行できる。

### 2. 既存実装のクロスプラットフォーム性
- `20261212-native-sql-workflow-plan-linux` で追加した `crates/hostserver/src/client/database/{workflow,plan}.rs` および `crates/hostserver/examples/hostserver_database_probe/{workflow,plan}.rs` は Unix 固有 API に依存しない純 Rust 実装であり、Windows MSVC でそのままビルド・実行できる。
- `scripts/tests/test_hostserver_database_live.py` および `scripts/tests/test_hostserver_database_probe.py` は Python 標準ライブラリのみで記述されており、`docs/reference/native-hostserver-database.md` に記載のとおり native Windows Python（`py -3 -I`）から Windows 版 `hostserver_database_probe.exe` を直接実行する契約（WSL Python の kill relay を使わない）に対応している。
