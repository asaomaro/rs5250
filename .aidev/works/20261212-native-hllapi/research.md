# Research: Native HLLAPI / EHLLAPI ブリッジ＆サーバー（T13.hllapi）

## 既存資産とサーバー境界の調査

1. **移行元 `../ts5250/crates/hllapi` の構造（参照専用で確認）**:
   - 外部クレート依存ゼロ（`std` のみ）の `cdylib` + `rlib` クレート（ライブラリ名 `ts5250hllapi`）。
   - C ABI 4 ポインタ入口（`hllapi`, `HLLAPI`, `WinHLLAPI`, `hllc`, `extern "system"` — 32-bit Windows では `stdcall`, 64-bit Windows / Linux では C 規約）。
   - ロジック・状態を DLL 側へ持たず、`{ "function": <i32>, "dataB64": "<b64>", "length": <i32>, "pos": <i32> }` を同期 HTTP で `POST /api/hllapi`（`TS5250_HLLAPI_URL`, `TS5250_API_TOKEN`）へ送信し、`{ "rc": <i32>, "dataB64": "<b64>" }` を書き戻す。
   - バッファ長超過時は `cap` バイトを超えて書かず（NUL 終端も付けない）、サーバー成功（`rc == 0`）時に切詰めが発生したら `HRC_DATA_ERROR (6)` と実書込長を返す。
2. **現行 `crates/server` の認証・端末境界**:
   - `crates/server/src/application/mod.rs`: `Api::routes` は全 `/api/*` ルートを `access::check` ミドルウェア配下へ載せており、Cookie および `Authorization: Bearer <token>` の認証・`Principal` 付与を共通化している。
   - `api.terminals.list(&api.authority, &actor)` および `api.terminals.find(&api.authority, &actor, &handle)` が既存の所有者／管理者境界を強制する。
   - `entry.publication()` は `Publication::Open(_, Some((display, version)), _)` を返し、`display.screen.snapshot(&ScreenLimits::default())` が非表示（パスワード）欄を既にマスクした `PublicScreen`（`geometry().rows()`, `geometry().cols()`, `cells()`）を提供する。
   - `entry.enqueue(&api.authority, actor.clone(), &version.to_string(), SavedAction::Tn5250(steps))` で `Interaction::Input(InputAction::MoveTo / Character / Key / Aid)` を Rust 側の単一編集・AID 経路へ投入できる。
3. **配布・検証環境**:
   - ルート `Cargo.toml` の `workspace.members` へ `crates/hllapi` を追加すると、Linux では `target/debug/libts5250hllapi.so`、Windows MSVC では `$env:TEMP\rs5250-win-target\debug\ts5250hllapi.dll` が生成される（`crates/hllapi` は外部依存 0 のため `Cargo.lock` の外部依存増なし・`--offline --locked` 維持可能）。
   - Windows 11 native Python の `ctypes.WinDLL(str(dll_path))` から `WinHLLAPI` / `hllapi` を直接呼び出すことで、実 Windows HLLAPI 利用側（DLL 動的ロード）と同等の E2E 検証ができる。
