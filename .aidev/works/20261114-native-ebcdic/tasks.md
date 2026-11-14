# タスク: EBCDIC文字変換

## 実装方針
契約採取と独立したUnicode表生成を先に確定し、codec、純DBCS/表示、テキストへ進む。タスクごとに検証・独立点検・strict verify・ローカルコミットしてから次に着手する。単一pure領域の中規模workで、入出力所有の変更がなくsubtask化しない。

## 作業順序と依存関係
共通のcrate/API/表を使うため直列。順序は各依存に従う。T6はtest工程で消化し、自前の製品差分を持たない。

## テスト方針
元実装のpure観測を新規出力先へ再採取しbyte一致を確認。独立UCM生成と全byte/全pair/encode表の照合、原版情報損失303件の差とACS数値の照合、UTF16/ShiftJIS fatal/改行の境界を確認。Rust契約はNodeなしPATH、両OSでworkspace検証と既存native smokeを実行する。実ホストの結果とは混同しない。

## リスク / 留意点
表の方向を逆引きで代用しない。原版の25未対応行、raw converterとCodePageの差、303補助文字の修正、Nodeの819挙動を記録。Unicode通知を同梱しACSの表現はコピーしない。

## タスク
- [x] T1: 合成契約と出所付き数値表を採取・生成する
      対象: 新規 `reference/ebcdic-oracle/generate.mjs`、`contracts/ebcdic/fixtures.json`、`scripts/generate-ebcdic-tables.py`、`crates/ebcdic/src/data/`、`licenses/Unicode-3.0.txt`、workのACS数値証拠。参照: research A1〜A5/F4〜F14、design表/契約採取
      依存: なし
      AC: AC1, AC2, AC3, AC4, AC5
- [x] T2: SBCSと混在DBCSのRust codecを追加する
      対象: `Cargo.toml`、必要な`Cargo.lock`、新規 `crates/ebcdic/{Cargo.toml,src/lib.rs,src/tables.rs,src/codec.rs,tests/contracts.rs}`。参照: research A1,A6/F1〜F5、design文字とcodec
      依存: T1
      AC: AC1, AC2, AC5
- [x] T3: 純DBCSと300補正・katakana/catalogを追加する
      対象: `crates/ebcdic/src/{codec.rs,tables.rs,katakana.rs,catalog.rs,lib.rs}`、`crates/ebcdic/tests/contracts.rs`。参照: research A2,A3/F5,F6,F10、design300/katakana/catalog
      依存: T2
      AC: AC2, AC3, AC4, AC5
- [x] T4: CCSIDテキストとOEM・UTF・ShiftJISを追加する
      対象: `crates/ebcdic/src/{text.rs,lib.rs,tables.rs,codec.rs}`、crate manifest/lock、`crates/ebcdic/tests/contracts.rs`。参照: research A4,A6/F11〜F14、designテキスト
      依存: T3
      AC: AC3, AC5
- [x] T5: 契約再採取・情報損失修正・親進捗の資料を同期する
      対象: 新規 `contracts/ebcdic/README.md`、`README.md`、必要な `docs/reference/ebcdic-compatibility.md`、親 `20261114-rust-webview-migration/{tasks,decisions}.md`。参照: research A5,A6、design対象範囲/ドメイン
      依存: T4
      AC: AC4, AC5, AC6
- [ ] T6: test工程でLinux/Windows全体とNodeなし起動を検証する
      対象: workspace fmt/clippy/test/build、compiled契約試験、既存native smoke、work `test-result.md`
      依存: T5
      AC: AC6
