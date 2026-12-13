# Design: Native HLLAPI / EHLLAPI ブリッジ＆サーバー（T13.hllapi）

## 0. 依拠する既存の事実と対象 AC

- 現行 `crates/server/src/application/mod.rs`（`Api::routes`）は `/api/*` を `access::check` ミドルウェアで保護しており、Cookie および `Authorization: Bearer` による認証と `Principal` の解決を共通化している。
- 現行 `crates/server/src/terminal/registry/mod.rs` は `api.terminals.list(&api.authority, &actor)` と `api.terminals.find(&api.authority, &actor, &handle)` で所有者／管理者境界を強制し、`RegisteredTerminal::publication()`（秘匿済み `DisplayUpdate`）と `RegisteredTerminal::enqueue()`（`SavedAction::Tn5250(Vec<Interaction>)`、`Interaction::Input(InputAction::MoveTo / Character / Key / Aid)`）を提供する。
- 現行 `crates/tn5250/src/screen/model.rs`（`Screen::snapshot(&ScreenLimits::default())`）は非表示（パスワード）欄のセルを `PublicContent::Space` へマスク済みの `PublicScreen` を返す。
- 対象要件（`requirements.md`）:
  - AC1: `crates/hllapi`（`ts5250-hllapi`）の外部依存 0・Windows MSVC/Linux 警告ゼロビルド、C ABI 4 入口、ユニットテスト合格。
  - AC2: `POST /api/hllapi` の認証・所有境界（未認証 401 → DLL `rc=9`、他者セッション拒否）、エラー／ログへの本文・トークン非露出。
  - AC3: `QUERY_SESSIONS(10)` → `CONNECT_PS(1)` → `QUERY_SESSION_STATUS(22)` → `COPY_PS(5)` / `COPY_PS_TO_STR(8)`（非表示欄マスク維持）。
  - AC4: `SET_CURSOR(40)` → `QUERY_CURSOR_LOC(7)` → `SEND_KEY(3)`（テキスト＋`@E` 等ニーモニック）→ `WAIT(4)` のホスト到達、`DISCONNECT_PS(2)` / `RESET_SYSTEM(21)` の `rc=0` と後続未接続 `rc=1`、未対応機能 `rc=10`。
  - AC5: Windows MSVC ビルド＆結合テスト（`crates/server/tests/hllapi.rs`）、Windows 11 Node 非依存 PATH 上の実 `ts5250hllapi.dll` E2E（`scripts/hllapi-windows-smoke.py`）、Linux テストおよび全体 `aidev smoke` 通過。

## 1. クレート `crates/hllapi`（`ts5250-hllapi`）

- `Cargo.toml`:
  - `name = "ts5250-hllapi"`, `version.workspace = true`, `edition.workspace = true`, `rust-version.workspace = true`, `license.workspace = true`
  - `[lib] name = "ts5250hllapi"`, `crate-type = ["cdylib", "rlib"]`
  - `[dependencies]` は空（`std` のみ）。ルート `Cargo.toml` の `workspace.members` へ `"crates/hllapi"` を追加。
- モジュール構成:
  - `src/b64.rs`: 標準 Base64 encode / decode（`std` のみ）。
  - `src/json.rs`: 最小限の JSON リクエスト生成（`{"function":...,"dataB64":"...","length":...,"pos":...}`）と応答パース（`rc`, `dataB64`, `length`）。
  - `src/http.rs`: 同期 `TcpStream` による `POST /api/hllapi`（`TS5250_HLLAPI_URL`, 既定 `http://127.0.0.1:3400/api/hllapi`; `TS5250_API_TOKEN` がある場合は `Authorization: Bearer <token>` 付与; タイムアウト 45 秒; HTTP ステータス 200 のみ本文返却、401/403/5xx や通信障害は `None` → `HRC_SYSTEM_ERROR = 9`）。
  - `src/lib.rs`:
    - `#[unsafe(no_mangle)] pub unsafe extern "system" fn hllapi / HLLAPI / WinHLLAPI / hllc(func: *mut c_int, data: *mut c_char, len: *mut c_int, rc: *mut c_int)`
    - `rc.is_null()` なら即返却、`func.is_null() || len.is_null()` なら `*rc = 2`（`HRC_PARAMETER_ERROR`）。
    - 入力読み取り: `function = *func`, `length = *len`, `pos = *rc`（HLLAPI 規約どおり入力時の `*rc` が `pos` / 位置引数を運ぶ）。`cap = if length > 0 { length as usize } else { 0 }`。`data.is_null() || cap == 0` なら入力バイト列は空（NULL 参照しない）、それ以外は `cap.min(64 * 1024)` バイトを NUL 終端に依存せず読み取る。
    - 応答書き戻し: HTTP POST 応答の `rc` を取得。`dataB64` がある場合は `cap` を超えず書き戻し（NUL 終端を付けない）、`out.len() > cap && server_rc == 0` なら `result = 6`（`HRC_DATA_ERROR`）、`*len = out.len().min(cap) as c_int`。`dataB64` がなくサーバーが `length` を返した場合は `*len = length`（`QUERY_CURSOR_LOC(7)` 用）。最後に `*rc = result` を書き戻す。
    - ユニットテスト: NULL ポインタ `rc=2`、`data == null` の安全処理、バッファ切詰め `rc=6`、接続失敗 `rc=9`、HTTP 401 → `rc=9`、ローカル TCP ループバックに対する `hllapi` / `WinHLLAPI` 往復。

## 2. サーバー側 `crates/server/src/application/hllapi.rs`

- `Api` へ `hllapi: Arc<hllapi::State>` を追加し、`Api::routes` へ `hllapi::routes(self.clone())`（`POST /hllapi` → 外部パス `/api/hllapi`）を統合する。
- **状態構造（`State`）**:
  - `Mutex<HashMap<String, UserState>>`（キーは `principal_key(&actor)`。ローカル単独モード時は `"local"`、アカウント有効時は利用者名）。
  - `UserState`: `active: Option<char>`（現在接続中の短縮名 `'A'`..`'Z'`）、`connections: HashMap<char, Connection>`（`handle: String`, `cursor: usize`（1 起点、初期値 1））。
  - 利用者の可視セッション一覧（`api.terminals.list(&api.authority, &actor)` の結果から `DisplayProtocol::Tn5250` のみを抽出し、作成順・最大 26 件）を短縮名 `'A'`..`'Z'` へ決定論的に割り当てる（他利用者のセッションや非 TN5250 端末は除外されるため越境接続不可）。
- **HTTP 契約（`POST /api/hllapi`）**:
  - ボディ上限 `MAX_HLLAPI_BODY = 256 * 1024`。
  - 要求 JSON: `{ "function": i32, "dataB64": String, "length": i32, "pos": i32 }`（`#[serde(rename_all = "camelCase", deny_unknown_fields)]`）。
  - 応答 JSON: `{ "rc": i32, "dataB64"?: String, "length"?: i32 }`（常に HTTP 200 で HLLAPI `rc` を返す。未認証時は既存 `access::check` が HTTP 401 を返す）。エラー・診断に `dataB64` 復元本文やトークンを出さない。
- **機能番号ディスパッチ**（未接続・端末消滅時は接続依存機能 `2, 3, 4, 5, 7, 8, 22, 40` すべて `rc = 1` (`HRC_NOT_CONNECTED`) を返す）:
  - `1` (`CONNECT_PS`): 入力先頭 1 文字を大文字化（`'A'`..`'Z'` 以外は `rc=2`）。可視 TN5250 一覧から該当インデックスのハンドルを解決（不在なら `rc=1`）。現在のスナップショットからカーソル位置（1 起点、未取得なら 1）を取得して `connections` に登録し `active = Some(ps)` で `rc=0`。
  - `2` (`DISCONNECT_PS`): `active` があれば解除・削除して `rc=0`、未接続なら `rc=1`。
  - `3` (`SEND_KEY`): アクティブ接続の端末と最新スナップショット（`rows`, `cols`, `version`）を取得（未接続・未表示なら `rc=1`）。入力バイト列を UTF-8 として解釈し、ニーモニック（`@E` Enter, `@T` Tab, `@B` BackTab, `@C` Clear, `@R` Reset, `@F` FieldExit, `@H` Home, `@L`/`@Z`/`@U`/`@V` 矢印, `@1`..`@9` F1..F9, `@a`..`@c` F10..F12, `@@` リテラル `@`）および通常文字を `Vec<Interaction>`（`Interaction::Input(InputAction::...)`）へ変換する。先頭に現在の `conn.cursor`（1 起点 → 0 起点 `(row, col)`、`cols` はスナップショットの `geometry.cols()`）への `Interaction::Input(InputAction::MoveTo { row, column })` を付け、`entry.enqueue` へ送信する。実行後に最新スナップショットのカーソル位置へ `conn.cursor` を同期し `rc=0`（入力抑止・拒否時は `rc=5`）。
  - `4` (`WAIT`): アクティブ接続（未接続なら `rc=1`）の最新スナップショットを最大 2 秒（50ms ポーリング）待機し、キーボードロック解除（`!display.status.keyboard_locked`）なら `rc=0`、タイムアウト時は `rc=5`（`HRC_INPUT_INHIBITED`）。
  - `5` (`COPY_PS`): アクティブ接続（未接続・未表示なら `rc=1`）の秘匿済み `PublicScreen` から `rows * cols` 文字（各セルの可視文字、非表示欄・空セルは空白 `' '`）をバイト列化して `dataB64` で返す（`rc=0`）。
  - `7` (`QUERY_CURSOR_LOC`): アクティブ接続（未接続なら `rc=1`）の `conn.cursor`（1 起点、`CONNECT_PS` で初期化・`SET_CURSOR(40)` で更新・`SEND_KEY(3)` 後に再同期）を `length` フィールドで返し `rc=0`。
  - `8` (`COPY_PS_TO_STR`): アクティブ接続（未接続・未表示なら `rc=1`）。`pos`（1 起点）と `length`（> 0）を検証し（範囲外なら `rc=2`）、秘匿済み画面テキストの部分列を `dataB64` で返す（`rc=0`）。
  - `10` (`QUERY_SESSIONS`): 可視 TN5250 セッション一覧を 12 バイト固定長レコード（オフセット `0`: 短縮名 `'A'`..`'Z'`, `1..9`: 空白 `0x20`, `9`: 種別 `'H'`, `10..12`: 空白 `0x20`）の連結として `dataB64` で返す（`rc=0`、DLL 側の `*len` には実書込バイト長が入る）。
  - `21` (`RESET_SYSTEM`): 呼び出し利用者の全接続と `active` をクリアして `rc=0`。
  - `22` (`QUERY_SESSION_STATUS`): アクティブ接続（未接続・未表示なら `rc=1`）の 18 バイト固定長レコード（オフセット `0`: 短縮名 1B, `1..12`: 予約 `0x00` 11B, `12..14`: `rows` u16 LE, `14..16`: `cols` u16 LE, `16..18`: 予約 `0x00` 2B）を `dataB64` で返す（`rc=0`）。
  - `40` (`SET_CURSOR`): アクティブ接続（未接続・未表示なら `rc=1`）。`pos`（1 起点）が `1..=(rows * cols)` の範囲内なら `conn.cursor = pos` として `rc=0`、範囲外なら `rc=2`。
  - その他: `rc = 10`（`HRC_FUNCTION_UNAVAILABLE`）を返す。

## 3. 検証計画

- **ユニットテスト（Windows MSVC & Linux）**:
  - `cargo test -p ts5250-hllapi --offline --locked`: NULL ポインタ `rc=2`、`data == null` 安全処理、バッファ切詰め `rc=6`、接続失敗／401 → `rc=9`、ローカルループバック往復。
- **サーバー結合テスト（`crates/server/tests/hllapi.rs`, Windows MSVC & Linux）**:
  - `cargo test -p ts5250-server --test hllapi --offline --locked`:
    1. 未認証 `POST /api/hllapi` → HTTP 401
    2. 別利用者（`otheruser`）は所有者のセッションを `QUERY_SESSIONS(10)` で見えず `CONNECT_PS(1)` → `rc=1`
    3. 所有者による `QUERY_SESSIONS(10)` → `CONNECT_PS(1)` → `QUERY_SESSION_STATUS(22)` → `COPY_PS(5)` / `COPY_PS_TO_STR(8)`（非表示欄マスク確認）
    4. `SET_CURSOR(40)` → `QUERY_CURSOR_LOC(7)` → `SEND_KEY(3)`（`"USER01@E"`）→ `WAIT(4)` で合成 TN5250 ホストへ編集＋Enter AID `0xF1` 到達
    5. 未対応機能 `999` → `rc=10`、`DISCONNECT_PS(2)` → `rc=0` 後の `COPY_PS(5)` → `rc=1`、`RESET_SYSTEM(21)` → `rc=0`
- **Windows 11 実 DLL 利用側 E2E（`scripts/hllapi-windows-smoke.py`）**:
  - Node.js 非依存 PATH 上で `ts5250-server.exe`（`--accounts` 有効、合成 TN5250 ホスト対向）を起動し、実ビルド済み `ts5250hllapi.dll` を `ctypes.WinDLL` で動的ロードして `WinHLLAPI` / `hllapi` を直接呼び出し、上記 1–5 に加え小バッファ `COPY_PS(5)` 切詰め（`rc == 6`, `*len == cap`）を検証する。
- **全体 smoke**: `DISPLAY=:98 aidev smoke`（Linux 既存経路非退行）。

## 4. AC トレーサビリティ

- AC1 → §1 `crates/hllapi`（依存 0・`cdylib`+`rlib`・4 入口・ユニットテスト）
- AC2 → §2 `POST /api/hllapi`（`access::check` + `api.terminals.list/find` 境界 + 秘密非出力）+ §3 認証・越境拒否検証
- AC3 → §2 `QUERY_SESSIONS(10)` / `CONNECT_PS(1)` / `QUERY_SESSION_STATUS(22)` / `COPY_PS(5)` / `COPY_PS_TO_STR(8)`（`PublicScreen` マスク）+ §3
- AC4 → §2 `SET_CURSOR(40)` / `QUERY_CURSOR_LOC(7)` / `SEND_KEY(3)` / `WAIT(4)` / `DISCONNECT_PS(2)` / `RESET_SYSTEM(21)` / 未対応 `rc=10` + §3
- AC5 → §3 Windows MSVC build/test + `crates/server/tests/hllapi.rs` + `scripts/hllapi-windows-smoke.py` + Linux テスト + `aidev smoke`
