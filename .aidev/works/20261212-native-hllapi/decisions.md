# Decisions: 20261212-native-hllapi

## D1: `crates/hllapi` は外部クレート依存ゼロの薄い C ABI ↔ HTTP 層に限定する
- **判断**: `crates/hllapi`（`ts5250hllapi.dll` / `libts5250hllapi.so`）は `std` のみで実装し、機能番号の意味解釈や画面状態は一切 DLL 側へ置かず、すべて `crates/server/src/application/hllapi.rs` へ集約する。
- **理由**: オフラインビルド（`--offline --locked`）の依存を増やさず、利用側のネイティブ DLL 再配布を最小化しつつ、認証・セッション所有・秘匿欄マスク・端末編集規則の単一真実源を `ts5250-server` / `ts5250-tn5250` に統一できるため。

## D2: HTTP 401/403/5xx は DLL 側で fail-closed（`HRC_SYSTEM_ERROR = 9`）とする
- **判断**: `crates/hllapi/src/http.rs` は HTTP ステータス 200 の応答のみ JSON パースし、401/403/5xx や通信障害は `None` を返して `HRC_SYSTEM_ERROR (9)` とする。
- **理由**: 認証失敗やサーバーエラーを誤って成功（`rc=0`）扱いするリスクを構造的に防ぎ、既存の `access::check`（401/403）境界をそのまま維持するため。

## D3: 画面読取は `PublicScreen`（秘匿済みセル）のみを投影する
- **判断**: `COPY_PS(5)` / `COPY_PS_TO_STR(8)` は `DisplayUpdate.screen.snapshot(&ScreenLimits::default())` の `PublicCell` のみからテキストを生成し、非表示（パスワード）欄の本文を一切参照しない。
- **理由**: `AGENTS.md` の秘匿規約に従い、HLLAPI 経由でも非表示欄の生値が露出しないことを型レベルで保証するため。
