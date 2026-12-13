# Task Results: 20261212-native-hllapi

## T1: 純 Rust C ABI 共有ライブラリ `crates/hllapi`（`ts5250-hllapi`）
- 変更ファイル: `Cargo.toml`, `Cargo.lock`, `crates/hllapi/Cargo.toml`, `crates/hllapi/src/{lib,b64,json,http}.rs`
- 外部クレート依存 0（`std` のみ）、`crate-type = ["cdylib", "rlib"]`、`hllapi` / `HLLAPI` / `WinHLLAPI` / `hllc`（`extern "system"`）を実装。
- 検証:
  - Linux: `cargo build -p ts5250-hllapi --offline && cargo test -p ts5250-hllapi --offline --locked`（警告 0、`3 passed; 0 failed`、`libts5250hllapi.so` 生成）
  - Windows MSVC: `cargo.exe build -p ts5250-hllapi --offline --locked && cargo.exe test -p ts5250-hllapi --offline --locked`（警告 0、`3 passed; 0 failed`、`ts5250hllapi.dll` 238,080 bytes 生成）

## T2: サーバー側 `POST /api/hllapi` ＆ 結合テスト
- 変更ファイル: `crates/server/src/application/hllapi.rs`, `crates/server/src/application/mod.rs`, `crates/server/tests/hllapi.rs`
- 既存 `access::check`（Cookie/Bearer 認証）と `api.terminals.list/find`（所有権境界）配下で 11 機能（`1,2,3,4,5,7,8,10,21,22,40`）＋未対応 `rc=10`・`PublicScreen` 秘匿マスク・`Interaction` 単一編集経路を実装。
- 検証:
  - Linux: `cargo test -p ts5250-server --test hllapi --offline --locked`（警告 0、`1 passed; 0 failed`）
  - Windows MSVC: `cargo.exe test -p ts5250-server --test hllapi --offline --locked`（警告 0、`1 passed; 0 failed`）

## T3: Windows 11 実 `ts5250hllapi.dll` 利用側 E2E ＆ 全体 smoke
- 追加ファイル: `scripts/hllapi-windows-smoke.py`
- 検証:
  - Windows 11 native Python (`C:\Windows\py.exe -3 -I scripts\hllapi-windows-smoke.py`, Node 非依存 PATH): exit 0（`dll_loaded: "ts5250hllapi.dll"`, `unauth_rc: 9`, `cross_user_rejected: true`, `hidden_field_masked: true`, `truncation_rc: 6`, `send_key_enter_wire: true`, `unknown_fn_rc: 10`, `disconnect_and_reset: true`, `server_exit_code: 0`）
  - Linux 全体 smoke: `DISPLAY=:98 $AIDEV smoke` 実行中。
