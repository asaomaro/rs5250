# Task Results — `20261212-native-customization-linux`

## T1: 外観・マクロ・ネイティブ TN5250 マクロ再生 API と結合試験
- **変更ファイル**: `crates/server/src/settings/store.rs`, `crates/server/src/application/mod.rs`, `crates/server/src/application/settings.rs`, `crates/server/src/application/macros.rs`, `crates/server/src/terminal/mod.rs`, `crates/server/src/terminal/input.rs`, `crates/server/src/application/terminals.rs`, `crates/server/tests/customization.rs`
- **検証**:
  - `cargo fmt -p ts5250-server -- --check`: exit 0
  - `cargo test -j 2 -p ts5250-server --test customization --offline --locked`: 3 passed, 0 failed（外観スコープ分離・範囲検証・省略時保全・再起動永続化、マクロ CRUD・暗号化保存・平文非露出・所有者分離・鍵なし 409 `MISSING_KEY` fail-closed、合成 TN5250 対向への `macro-step` サーバー内復号差し込みと未認証/他ユーザー/不存在/重複範囲拒否）
  - 独立 T1 `taskcheck`（`952e4c5b-3aa6-45f7-8fbb-b35e5f322b11`）: `VERDICT: PASS` (`MUST: 0 / SHOULD: 1 / NIT: 3`)、SHOULD-1（`SecretFieldValue` の `Drop` 時 `zeroize`）も即時反映・再テスト済み
- **進捗台帳への影響**: UI 結線・Linux 実 WebView 検証未完了のため `docs/migration/progress.json` 未変更。
