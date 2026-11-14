# レビューガイド: 公開境界の契約baseline

## 問題と結果
原版の公開面を初期5APIだけで代表させると、移植時に入口や省略値を落とす。実登録・schema・型閉包・実応答を別の観測として保存し、Rustの通常試験からNodeなしで辿れるようにした。

## 読む順序
1. `contracts/api/README.md` と `docs/reference/api-contract-coverage.md` で検証範囲と残りを見る
2. `reference/api-oracle/generate.mjs` / `metadata.mjs` で新規出力先限定、原版外出力、入力fingerprint、環境隔離を見る
3. `surfaces.mjs` は実Hono登録/SDK一覧、`ws-declarations.mjs` はTypeChecker閉包と代入、`fixtures.mjs` は通信禁止下の合成実行。それぞれの結果を同じmetadataで保存する
4. `crates/server/tests/support/ws_contract.rs` は保存済み契約の整合性・宣言witness・観測境界を検査する。`server.rs` の追加試験だけが初期5APIを実Rust HTTPと比較する

## 主な判断と制約
- 巨大JSONは手編集せず、独立した新規snapshotのbyte一致を確認して一組で更新する。通常cargoは旧版を起動しない
- 宣言のoptional/undefined/nullとruntimeの値を混同しない。試験専用型readerを本番validatorへ転用しない
- MCP output未宣言4件、HLLAPI未接続でのrc先行、TS classメンバー未展開を保持する。全機能互換の証明ではない
- Nodeが受理する孤立surrogateをRust Valueが拒否する差は隠さない。本番wire表現はT13へ残す
- 参照Nodeは製品依存へ戻さず、実ホスト・既存利用者設定・ACS独占物の表現をfixtureへ含めない

## 検証
Linux24/Windows23 Rust試験、両OSのnative smoke各5とWindows helperが成功。通常契約試験はNodeなしPATHで実行済み。詳細はtest-result.md。人間レビューとリモート公開は未実施。
