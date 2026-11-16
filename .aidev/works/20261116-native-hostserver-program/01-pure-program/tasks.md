# タスク: pure program基礎

## 実装方針

親tasks T1の凍結scopeを当初5 taskへ具体化する。親design/architecture/researchを継承し、範囲を再決定/再分割しない。strict text→値/基礎型→RLE→要求→返信/診断をproducer順に固める。この子の合格はpure基礎のみで、async consumer/実機/GUI/PCMLの合格ではない。

## 作業順序と依存関係

下の依存に従い直列に進む。各taskはroot検証/独立点検/strict/local commit/clean確認後に次へ進む。原典照合・Windows/Cargo/fmt/mutation/工程/tasks/commitはroot。internal Rust authorと独立点検は別担当へ委譲できる。

## リスク / 留意点

新規native契約でありNode API/JS値/初回移行/aliasを作らない。親researchの合成数値観測は回帰oracleだが、vendor表現/実資格情報/実payloadを写さない。secretは非Clone/自動Serialize無し/Debug非露出、失敗時もcaller出力sliceを途中変更しない入口を基本とする。未知fieldはrawを保持してunsupportedを明示し、補完や切捨てを成功へ変えない。

## テスト方針

各taskでLinux/Windowsの対象package通常test/clippy、必要なdefault/client結合型検査とcompiled Node無しを実行し、数値oracle/境界/異常と意味あるmutationで反証する。通常testにNode/Java/ACS/live依存を入れない。子の正式test/reviewはpure範囲の全体回帰/内部規約/親契約を確認し、親統合testの実機/GUI/全workspaceを代弁しない。

## タスク

- [x] T1: ebcdicへallocation不要のstrict UTF8/UTF16/SBCS/mixed/pure DBCS count/emitを追加する。BOM/NELを保存し、不正列/置換/Unicode往復不一致を拒否する。出力不足/不正入力で部分書込みしない
      対象: `crates/ebcdic/src/codec.rs` `Codec`/新規`strict.rs`/`lib.rs`/tests — 親research A5/A8、architecture C1
      依存: なし
      AC: AC1, AC3, AC6
- [x] T2: program moduleの固定error/limits/用途付き名前/能力/引数とexact native値を追加する。63桁decimal・integer/float bits・固定textの型/領域/精度・消去所有を検証する
      対象: `crates/hostserver/src/{lib,secret,limits,error}.rs`/新規`program::{mod,error,limits,names,values}`/Cargo.toml/tests — 親research A1/A6/F8/F20/N6、architecture C2/C4
      依存: T1, T6
      AC: AC1, AC3, AC6
- [x] T3: 2byte-pattern RLEのcount/emit・入力+仮想zero suffix圧縮を追加する。予算/escape/repeat/count上限と宣言長/実長の分離を数値表と異常回帰で固定する
      対象: 新規`crates/hostserver/src/program/rle.rs`/tests/data — 親research F5/N1/N2/N5、architecture C3
      依存: T2
      AC: AC1, AC3, AC6
- [x] T4: 属性/command/programのtyped要求とPreparedRequestを実装する。能力/名前/全引数を先行検査/予約してemitし、通常相関bindはalloc無しにする。message option/usage/null/zero省略/圧縮を原典数値表で検証する
      対象: 新規`crates/hostserver/src/program/wire.rs`、既存`wire.rs::encode_frame`/tests/data — 親research A1/F1..F6/N1/L8、architecture C3/一回の通信要求
      依存: T3
      AC: AC1, AC3, AC6
- [x] T5: 属性/command/program terminal返信と旧固定/CP1106/26field CP1107診断のraw owner/rangeを実装する。出力数・要求対応・RLE実長・未知metadata・不正構造/幅/予算を検証する
      対象: 新規`crates/hostserver/src/program/{wire,messages}.rs`/tests/data、既存`handshake/diagnostic.rs`（envelopeの参照のみ） — 親research A4/F2/F6/F7/N5/L8/L10、architecture C3/rawとtyped
      依存: T4
      AC: AC1, AC3, AC6

- [x] T6: coding中のACS実測で判明したSBCS scalarとmixed stateの不一致をownerで訂正する。mixed930/939 Euro、純SBCS290/1027とmixedのgenuine SO/SI lookup、mixed mode依存shiftを修正し、strict/既存Codecの双方と数値oracle/旧決定の同期を検証する
      対象: `crates/ebcdic/src/codec.rs`/`strict.rs`/tests、`contracts/ebcdic`と必要なreference/過去決定の同期 — 子verification t1-sbcs-source/t1-mixed-sbcs-source/t1-scalar-source/t1-shift-source、decisions D3
      依存: T1
      AC: AC1, AC3, AC6

## 子の着地

全task完了後cross点検とpure範囲の正式test/reviewを行い、cursorを次の子へ進める。親T1のチェックをrootが同期する。親での全consumer結合検証が済むまで親T4/全体移行を完了としない。
