# レビューガイド: 純粋baseのRust移植

## 変更概要 / 目的
共通語彙とCSV/SQL/文字幅を `ts5250-base` へ追加した。実行時依存を持たず、Nodeのない通常のRust試験で原版の合成契約を比較する。base全体や端末機能の完了ではない。

## 重要ポイント
- 参照generatorは旧版のcompiled関数を明示実行するためだけに存在し、通常のcargo試験から呼ばない。JSONにはsrc/dist hashと採取版を保持する
- ECMAScriptの空白を共有helperで定義する。BOMをtrimする一方、NELをtrimしない。CSV先頭BOMを1つだけ除く規則は別に保持する
- SQLのoffsetと要約長はUTF-16 unit。要約の出力に孤立surrogateがあっても `Vec<u16>` で保持する。表示のlossy変換は利用側が明示する
- 文字幅2表は包含関係にない。CSVでは空行の除去、引用付き空値、物理行を別々に扱う

## 処理フロー
```mermaid
flowchart LR
  O[原版の純粋関数] -->|参照環境で明示採取| G[reference generator]
  G --> F[Git上の合成JSON fixture]
  F --> T[Rust契約試験]
  B[純粋base library] --> T
  B --> P[後続のprotocol / server]
```

## 主要な変更箇所
- [reference/base-oracle/generate.mjs:1](../../../reference/base-oracle/generate.mjs#L1) — 合成入力と出所。実機や秘密ファイルを読まない
- [crates/base/src/whitespace.rs:1](../../../crates/base/src/whitespace.rs#L1) — JSとRustの空白差を吸収
- [crates/base/src/csv.rs:14](../../../crates/base/src/csv.rs#L14) — 引用状態と物理行。reviewのカウンター幅修正は[decisions D3](decisions.md)
- [crates/base/src/sql.rs:34](../../../crates/base/src/sql.rs#L34) / [要約:125](../../../crates/base/src/sql.rs#L125) — UTF-16位置とslice、引用/コメント/複合文
- [crates/base/tests/contracts.rs:1](../../../crates/base/tests/contracts.rs#L1) — 保存済みfixtureを直接比較

## リスク / 確認したい点
macOSは未検証。JSの任意objectや非整形式入力全体のFFIは対象外。CSVのi32を超える行数の巨大入力は実行しておらず、カウンター型をusizeに明示したことと通常行番号fixtureの確認に限定する。実機入力・認可・秘密保存・フロントエンドbuildのNode排除は親workへ残る。
