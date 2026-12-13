# Review: 20261212-native-hllapi

- 判定: **APPROVED**（独立最終レビュー subagent `Independent Final Native HLLAPI Reviewer` による fresh 検証＋修正再レビュー）
- MUST: 0 件（初回指摘 2 件を修正・再検証し解消）
  1. `Mutation::is_accepted()` を追加し、`HF_SEND_KEY` で拒否／抑止時に `HRC_INPUT_INHIBITED (5)` を返すよう修正（`@R` Reset 先頭時の `MoveTo` スキップと保護セル `rc=5` → `@R` 解除の回帰テストを追加）。
  2. `crates/hllapi/src/http.rs` に `Origin: http://{host}:{port}` ヘッダーを追加し、ローカルモードおよび未認証 HTTP 401 経路を正常化。
- SHOULD: 0 件（初回指摘 1 件を修正し解消：`HF_QUERY_CURSOR_LOC (7)` の端末生存チェック追加）
- NIT: 解消済み（`data.is_null()` 時の `*len = 0` ガード、`json.rs` のバイトスライス一致）

## 点検要点

- AC1〜AC5 すべて実証拠（`crates/hllapi` 依存 0・Linux/Windows MSVC ビルド＆ユニット 3/3、`crates/server/tests/hllapi.rs` Linux/Windows MSVC 1/1、Windows 11 実 `ts5250hllapi.dll` `ctypes.WinDLL` E2E `scripts/hllapi-windows-smoke.py`、全体 `aidev smoke` 19/19）で確認。
- Node.js 実行時依存なし・旧版互換層なし・秘密ログ非露出・利用者所有ファイル無変更を確認。
