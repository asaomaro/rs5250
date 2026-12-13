# Tasks: Native HLLAPI / EHLLAPI ブリッジ＆サーバー（T13.hllapi）

- [x] T1: ルート `Cargo.toml` へ `crates/hllapi` を追加し、外部クレート依存ゼロの C ABI 共有ライブラリ（`hllapi`, `HLLAPI`, `WinHLLAPI`, `hllc`）とユニットテストを実装する
      対象: `Cargo.toml`, `crates/hllapi/Cargo.toml`, `crates/hllapi/src/lib.rs`, `crates/hllapi/src/b64.rs`, `crates/hllapi/src/json.rs`, `crates/hllapi/src/http.rs`
      壊れ得る操作: workspace build（Linux / Windows MSVC）
      確認: Windows MSVC・Linux 両方で `cargo build -p ts5250-hllapi --offline --locked`・`cargo test -p ts5250-hllapi --offline --locked`（警告 0・全合格）
      AC: AC1, AC5

- [x] T2: `crates/server/src/application/hllapi.rs` と `POST /api/hllapi` ルート、および結合テスト `crates/server/tests/hllapi.rs` を実装する
      対象: `crates/server/src/application/hllapi.rs`, `crates/server/src/application/mod.rs`, `crates/server/tests/hllapi.rs`
      壊れ得る操作: 既存の `/api/*` 認証・端末 API
      確認: Windows MSVC・Linux 両方で `cargo test -p ts5250-server --test hllapi --offline --locked`（警告 0・全合格）
      AC: AC2, AC3, AC4, AC5

- [x] T3: `scripts/hllapi-windows-smoke.py` を作成し、Windows 11 Node 非依存 PATH 上で実ビルド済み `ts5250hllapi.dll`（`ctypes.WinDLL`）＋ `ts5250-server.exe` ＋ 合成 TN5250 ホストの利用側 E2E と `DISPLAY=:98 aidev smoke` を検証する
      対象: `scripts/hllapi-windows-smoke.py`
      壊れ得る操作: なし（新規検証スクリプト）
      確認: Windows 11 `py -3 -I scripts\hllapi-windows-smoke.py`、`DISPLAY=:98 aidev smoke`
      AC: AC1, AC2, AC3, AC4, AC5
