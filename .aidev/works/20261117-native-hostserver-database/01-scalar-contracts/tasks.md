# タスク: SQL scalarと共有数値・予算契約

## 実装方針

親T1のscopeだけを分解する。shared numericの所有移動を先頭の単一コミットにし、その核を使う新SQL値producerを作る。error/retained/work→数値→文字/バイナリ/Boolean→日時→cell/保証の順で、後続wire parserが使うpure契約を固定する。I/O/remote LOC/format parserはこの子で作らない。親design/architectureを継承し再分割しない。

## 作業順序と依存関係

下の`依存:`に従う。ScalarType/ValueDescriptorはSQL値の幅/precision/scale/CCSID/variable prefixの検査入力で、02がwire metadataから変換する。02のparser/column名前ownerを先に作らない。各taskの適切なLinux/Windows通常検証/独立点検/strict/local commit/clean後に次へ進み、最後にcrossと子正式test/reviewを行う。

## リスク / 留意点

rootがactual ACSの該当methodを開いて事実だけを確認し、コード/コメント表現を移さない。Programの受理集合/63桁/negative zero/scale/NaN/秘密・capacity契約を変えず、所有元直参照へ移す。NumericErrorをProgramErrorへ明示mapし、旧再輸出aliasを残さない。

入力Vec/Stringのcapacity、返却rawとtyped/保持leaseの同時存在を数える。NULLとmapping error、unsupportedと正常値を分ける。未測定host効果をpure合格へ混ぜず、Java/Node/ACS/実機は通常test不要。Sourceのdecimal切捨て/NaN canonical化/scale付き整数欠落はコピーしない。

## テスト方針

T1は既存Program/CL/PCMLの通常fixture全体と直接numeric fixture、T2〜T6は独立合成bytes/値の正常・境界・異常/入出力不変/所有予算をLinux/Windowsで検証する。単なるgetter複写テストを増やさず、違う誤実装を落とすoracleを使う。native依存方向/旧Decimal再輸出無し、Debug/Display非露出、Clone/Serializeの非公開を適切なcompile-fail/走査で確認する。

意味変異はrootがsource snapshot凍結中に一件ずつ適用/実行/復元する（scale切捨て、負zero欠落、capacity課金欠落、mappingをNULL化等）。各taskの結果は子reviewタスク点検ログ、最終通常結果は子test-resultへ記録する。Source/native2fresh安全live/全workspace/GUIは親統合であり、この子の合格へ書かない。

## タスク

- [x] T1: Decimal/packed/zonedの厳密数値核をnumericへ移し、全Program/CL/PCML利用側を所有元直参照へ更新する。型幅/符号/scale/入力構文と既存エラー意味を維持し、再輸出を置かない
      対象: 新規`crates/hostserver/src/numeric.rs`、既存`program/values.rs::{Decimal,decimal_shape,ValueType}`、`program/cl.rs`、`program/pcml/value.rs`、`lib.rs`、全Decimal利用tests — 親research A5/F14/F16、architecture C1
      依存: なし
      AC: AC1, AC3, AC6
- [x] T2: DatabaseError/閉じたkind、検証済みlimits、retention leaseと単調workのpure基礎を実装する。所有/過大capacity/返却owner生存中の再課金/overflowを反証する
      対象: 新規`crates/hostserver/src/database/{mod,error,limits}.rs`、既存`secret::SecretBytes`参照 — 親research A4/F16、architecture C2
      依存: T1
      AC: AC1, AC6
- [x] T3: ScalarType/ValueDescriptorとexact整数scale/floatbits/packed/zonedのnative SQL値・count/encode/decodeを実装する。NULLやLOCを整数へ押し込まず、丸め/切捨て無し、呼出し側bufferの原子的出力を検証する
      対象: 新規`database/value.rs`と値回帰、`database/limits.rs::{OperationWork::limits,RetentionLease::charged_bytes}` — 親research F14/F22/F23/F29/F34/F39、architecture C1/C2/C4
      依存: T2
      AC: AC1, AC3, AC6
- [x] T4: descriptor駆動のText/Binary/Boolean/inline LOB値をstrict codecと予算へ結び、prefix bytes/2byte units、固定padding保持、不正値/未対応CCSID、count/emitの境界を実装・検証する
      対象: `database/value.rs`、既存`crates/ebcdic/src/strict.rs::StrictCodec`と値回帰 — 親research A4/F14/F29/F34、architecture C4
      依存: T3
      AC: AC1, AC3, AC6
- [x] T5: ISO Date/Time/Timestampのsecret値とwire変換を実装し、year0001/9999、hour24、fraction0..12、無効日付/桁/精度の拒否を検証する。timezone推測/日時正規化をしない
      対象: `database/value.rs`/必要時新規`database/temporal.rs`、値回帰 — 親research F29/F34、architecture C4
      依存: T4
      AC: AC1, AC3, AC6
- [x] T6: SqlCellのNULL/MappingError/Unsupportedと有界raw/descriptor・explicit borrow/消去を仕上げ、保持ownerが残る間のlimits、非露出/非Clone/非Serialize/依存境界を横断検証する。新pure契約/未対応と02への手渡しを記録する
      対象: `database/{value,error,limits,mod}.rs`、新規`database/cell.rs::{RawRegion,SqlCell,SqlCells}`、`limits.rs`のcrate-private台帳identity、新規`tests/database_values.rs`/境界試験、子review/test-result — 親research F27/F29、architecture C2/C4
      依存: T5
      AC: AC1, AC3, AC6
