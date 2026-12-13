# Test Result: 20261212-native-hllapi

- 対象 HEAD: `d1c690c` + 本 work 差分（`Cargo.toml`, `Cargo.lock`, `crates/hllapi/*`, `crates/server/src/application/{mod,hllapi}.rs`, `crates/server/tests/hllapi.rs`, `scripts/hllapi-windows-smoke.py`）
- 受入経路への影響: `T13.hllapi`（`1/14`）を受入可能にする

## 実行結果

1. **`ts5250-hllapi` ビルド＆ユニットテスト（Linux / Windows MSVC）**
   - Linux: `cargo test -p ts5250-hllapi --offline --locked` → **PASS**（警告 0、`3 passed; 0 failed`、`target/debug/libts5250hllapi.so`）
   - Windows MSVC: `cargo.exe build -p ts5250-hllapi --offline --locked && cargo.exe test -p ts5250-hllapi --offline --locked` → **PASS**（警告 0、`3 passed; 0 failed`、`ts5250hllapi.dll` 238,080 bytes）
2. **サーバー結合テスト `crates/server/tests/hllapi.rs`（Linux / Windows MSVC）**
   - Linux: `cargo test -p ts5250-server --test hllapi --offline --locked` → **PASS**（警告 0、`1 passed; 0 failed`）
   - Windows MSVC: `cargo.exe test -p ts5250-server --test hllapi --offline --locked` → **PASS**（警告 0、`1 passed; 0 failed`）
3. **Windows 11 実 `ts5250hllapi.dll` 利用側 E2E（Node 非依存 PATH）**
   - コマンド: `C:\Windows\py.exe -3 -I scripts\hllapi-windows-smoke.py`
   - 結果: **PASS**（exit 0、`{"ok": true, "node_free_path": true, "dll_loaded": "ts5250hllapi.dll", "unauth_rc": 9, "cross_user_rejected": true, "hidden_field_masked": true, "truncation_rc": 6, "send_key_enter_wire": true, "unknown_fn_rc": 10, "disconnect_and_reset": true, "server_exit_code": 0}`）
4. **全体 smoke（Linux 非退行）**
   - コマンド: `DISPLAY=:98 $AIDEV smoke`
   - 結果: **PASS**（exit 0、19/19 本すべて通過、`metrics.yml` 記録済み）

## 未検証・対象外

- 実 IBM i ホスト対向、32-bit x86 DLL ビルド、上記 11 機能以外の拡張 HLLAPI 機能番号は本 work の対象外。
