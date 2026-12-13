# Requirements: Native HLLAPI / EHLLAPI ブリッジ＆サーバー（T13.hllapi）

## 目的

Windows native（および Linux）の HLLAPI / EHLLAPI 利用側から、薄い純 Rust C ABI 共有ライブラリ（`ts5250-hllapi`: `ts5250hllapi.dll` / `libts5250hllapi.so`、`hllapi` / `HLLAPI` / `WinHLLAPI` / `hllc`）経由で `ts5250-server` の `POST /api/hllapi` へ接続し、認証・所有権境界の下で端末セッション一覧取得・接続（取得）・画面読取（秘匿欄マスク維持）・カーソル設定・キー／AID 入力・待機・切断・システムリセット・異常系／未対応機能拒否までを完了できることを実装および Windows native 実 DLL 結合検証で確認し、`T13.hllapi`（`1/14`）を受入可能にする。

## スコープ

- 対象経路: `T13.hllapi`（`Windows native`, 重み `1/14`）
- 対象コンポーネント:
  - ルート `Cargo.toml`: `crates/hllapi` をワークスペースメンバーへ追加
  - `crates/hllapi`（パッケージ名 `ts5250-hllapi`, ライブラリ名 `ts5250hllapi`, 外部クレート依存 0, `crate-type = ["cdylib", "rlib"]`）:
    - C ABI 4 ポインタ入口（`hllapi`, `HLLAPI`, `WinHLLAPI`, `hllc`, `extern "system"`）
    - NULL ポインタ検証（`HRC_PARAMETER_ERROR = 2`）、バッファ上限超過時の非破壊切詰め＋`HRC_DATA_ERROR = 6`、`POST /api/hllapi` 同期 HTTP 送信（`TS5250_HLLAPI_URL`, `TS5250_API_TOKEN`）、障害・応答破損・認証拒否時の `HRC_SYSTEM_ERROR = 9`
  - `crates/server/src/application/hllapi.rs` および `crates/server/src/application/mod.rs`:
    - `POST /api/hllapi` ルート追加（既存 `access::check` 認証・認可ミドルウェア配下）
    - 利用者ごとの HLLAPI 接続状態管理（短縮名 `A`〜`Z` ↔ 端末ハンドル＋1 起点論理カーソル）
    - 中核 HLLAPI 機能番号の実装: `CONNECT_PS(1)`, `DISCONNECT_PS(2)`, `SEND_KEY(3)`, `WAIT(4)`, `COPY_PS(5)`, `QUERY_CURSOR_LOC(7)`, `COPY_PS_TO_STR(8)`, `QUERY_SESSIONS(10)`, `RESET_SYSTEM(21)`, `QUERY_SESSION_STATUS(22)`, `SET_CURSOR(40)`
    - 戻り値規約: 成功 `HRC_OK = 0`、未接続／不正 PS `HRC_NOT_CONNECTED = 1`、パラメータ不正 `HRC_PARAMETER_ERROR = 2`、入力抑止／ビジー `HRC_INPUT_INHIBITED = 5`、データ切詰め `HRC_DATA_ERROR = 6`、システムエラー `HRC_SYSTEM_ERROR = 9`、未対応機能番号の fail-closed 拒否 `HRC_FUNCTION_UNAVAILABLE = 10`
    - 画面読取は既存 Rust 側の秘匿済み `DisplayUpdate` を使い、非表示（パスワード）欄の本文を一切露出しない
    - ログ・エラー応答へ入力本文や認証トークンを出さない
  - 結合試験・非退行検証:
    - `crates/server/tests/hllapi.rs`: サーバー側 HLLAPI 結合試験（Windows MSVC・Linux 両方で実行）
    - `scripts/hllapi-windows-smoke.py`: Windows 11 native Python（`ctypes.WinDLL`, Node.js 非依存 PATH）から実ビルド済み `ts5250hllapi.dll` を動的ロードし、起動済み `ts5250-server.exe`＋合成 TN5250 ホストに対して利用側 E2E を検証
    - 全体 smoke（`aidev smoke`）による Linux 既存経路の非退行確認
- 非対象（本 work では変更・主張しない）:
  - 旧 Node.js 版 API や TS 互換層の追加
  - 実 IBM i ホスト接続・32-bit x86 ビルド・上記 11 機能以外の拡張 HLLAPI 機能番号の網羅的対応
  - 既存 Vue UI（`ui/src/`）の変更

## 受け入れ基準

- [x] AC1: `crates/hllapi`（`ts5250-hllapi`）が外部クレート依存ゼロで Windows MSVC（`ts5250hllapi.dll`）および Linux（`libts5250hllapi.so`）の両方で警告ゼロビルドでき、C ABI エントリ（`hllapi`, `HLLAPI`, `WinHLLAPI`, `hllc`）とユニットテスト（NULL ポインタ `rc=2`、バッファ切詰め `rc=6`、接続失敗 `rc=9`、base64/JSON/HTTP 往復）が合格する。
- [x] AC2: `POST /api/hllapi` が既存認証・所有境界の下で動作し、未認証要求を拒否（HTTP 401 → DLL 側 `rc=9`）し、別利用者が所有する端末セッションへの `CONNECT_PS(1)` および `QUERY_SESSIONS(10)` 露出を拒否する。また、エラー応答・診断出力に入力本文や認証トークンを含めない。
- [x] AC3: 認証済み HLLAPI 利用側が `QUERY_SESSIONS(10)` → `CONNECT_PS(1)` → `QUERY_SESSION_STATUS(22)` → `COPY_PS(5)` / `COPY_PS_TO_STR(8)` を完了でき、通常画面テキストを取得しつつ非表示（パスワード）欄は空白でマスクされて生値が出ない。
- [x] AC4: 接続済みセッションに対して `SET_CURSOR(40)` → `QUERY_CURSOR_LOC(7)` → `SEND_KEY(3)`（テキストおよび `@E` 等のニーモニック）→ `WAIT(4)` を実行すると、合成 TN5250 ホストへ期待フィールド編集と AID 電文が到達する。`DISCONNECT_PS(2)` / `RESET_SYSTEM(21)` 自体は `rc=0` で完了し、その後続の接続依存操作（`COPY_PS(5)` 等）は未接続（`rc=1`）で失敗する。未対応機能番号は `rc=10`（`HRC_FUNCTION_UNAVAILABLE`）で失敗する。
- [x] AC5: Windows MSVC の `ts5250-hllapi`・`ts5250-server` ビルド＆ユニット／結合テスト（`crates/server/tests/hllapi.rs`）が警告・失敗ゼロで通り、Windows 11 Node.js 非依存 PATH 上で実 `ts5250hllapi.dll` を `ctypes.WinDLL` で呼び出す `scripts/hllapi-windows-smoke.py` が合格し、Linux 側テストおよび全体 `aidev smoke` が通過する。
