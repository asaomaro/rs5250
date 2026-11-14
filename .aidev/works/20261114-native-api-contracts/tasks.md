# タスク: 公開境界の契約baseline

## 実装方針
実登録と出所を先に確定し、WS宣言の閉包、実行由来fixture、Rust試験へ順に進む。各タスクは検証・独立点検・ローカルコミット後に次へ進む。単一の契約baselineを段階実装する中規模workでありsubtask化しない。

## 作業順序と依存関係
順序の正典は各タスクの `依存:`。共通採取器と出力を共有するため直列に進める。新規output-dirへ採取し、成功したJSONだけを比較してbaselineへ反映する。

## リスク / 留意点
実登録とAST、declarationとruntime、schemaと認可を混同しない。未実行の入口を成功扱いせず、対応表へ残す。既存利用者設定/.envを読み込まず、ホストへ接続する操作を呼ばない。

## テスト方針
参照環境の再採取byte一致と独立した集合/境界assert、TypeCheckerの代入結果、原版の実応答を使う。Rust試験は保存済みJSONと既存初期APIを比較し、NodeなしPATHでも実行する。Linux/Windowsでworkspace fmt/clippy/testと必要な起動確認を通す。

## タスク
- [x] T1: 公開入口の実登録・MCP schemas・TS entryと出所を採取する
      対象: 新規 `reference/api-oracle/{generate,surfaces,metadata}.mjs`、`contracts/api/surfaces.json`。参照: research A1,A2,A4,A5
      依存: なし
      AC: AC1, AC3, AC5
- [x] T2: WS型閉包と宣言witnessを採取する
      対象: 新規 `reference/api-oracle/ws-declarations.mjs`、`contracts/api/ws-declarations.json`、共通 `generate.mjs`、`metadata.mjs` の宣言拡張子許可、共通metadataに依存する `contracts/api/surfaces.json` の同期。参照: research A3、design nodes/witnesses
      依存: T1
      AC: AC2, AC5
- [x] T3: 原版の安全なHTTP/WS/MCP/HLLAPI応答を合成fixtureへ採取する
      対象: 新規 `reference/api-oracle/fixtures.mjs`、`contracts/api/fixtures.json`、共通 `generate.mjs`、全出力共通metadata/coverageの `contracts/api/{surfaces,ws-declarations}.json` 同期。参照: research A1〜A4/F5,F7,F8,F10,F11
      依存: T2
      AC: AC4, AC5
- [x] T4: 保存済み契約とRust初期APIをNodeなしで比較する
      対象: `crates/server/tests/server.rs`、新規 `crates/server/tests/support/ws_contract.rs`、必要な `crates/server/Cargo.toml`/`Cargo.lock`。参照: research A6
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5
- [x] T5: 契約の適用範囲・再採取・後続担当と親進捗を同期する
      対象: 新規 `contracts/api/README.md`、`README.md`、親 `20261114-rust-webview-migration/{tasks.md,decisions.md}`、必要な `docs/reference/api-contract-coverage.md`。参照: design coverage/対象範囲
      依存: T4
      AC: AC1, AC3, AC5, AC6
- [x] T6: test工程で両OSの全体検証と起動影響を確認する
      対象: workspace fmt/clippy/test、既存 `aidev smoke`/Windows smoke、work `test-result.md`
      依存: T5
      AC: AC6

T6は製品差分を生まずtest工程で消化する（decisions D3）。
