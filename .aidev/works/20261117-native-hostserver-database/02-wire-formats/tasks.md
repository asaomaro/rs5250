# タスク: SQL pure wire / metadata / rows

## 実装方針

親T2のscopeだけを分解する。01のnumeric/limits/value/temporal/cellを所有元から使い、既存共通wireの20byte headerにSQL template20byteを加えて扱う。要求と返信、同CP番号の属性/statement/SQLCAの意味を分ける。default pureを維持し、SQL会話・台帳/token・実socket・stream decoder・probe/UIを作らない。

## 作業順序と依存関係

下の`依存:`に従う。共通所有/envelopeを先に固定し、operation別CPと診断、RLE、format、rowの順でconsumerへ渡す。T1ではRLE/未対応形式を明示拒否し、T5までに対応RLEを結線する。LOCのprivate wire記録はT7で最小定義し、T9がwire payloadを完成させる。03/04がremote能力を登録するまでpublic tokenを作らない。再splitしない。

実装は直列。各taskの適切な両OS通常検証・独立点検・strict・明示stage・秘密scan・local commit/cleanの後に次へ進む。最後にcrossと子正式test/reviewを行う。

## リスク / 留意点

- 原典直読/bytecode/Source pure・実機照合はrootだけが行い、委譲は内部整合/実装に限る。vendorコード/コメントを写さず、実資格情報・host識別子/raw/digestを追跡しない
- 親C3の40byte template表現はF45で訂正済み。common header20＋SQL20、CP開始40。reply+30はSource getter名以上の意味/host echo/result数を推測しない
- shared backingと各container/header、圧縮前後の同時保持/実capacityとwork全passを計上する。scalar viewのValueBytes capをmetadata/SQLCA等の非scalar rangeへ誤適用せず、public scalar capを弱めない
- Sourceのunderfill zero補完、切捨て、未知CPのlast-wins、-2→NULLを再現しない。SQLCA/host RC/警告とdata/EOFを混同しない。mapping/unknownでも全spanを先検査する
- 01のmetadataはsigned precision/scale、CCSIDはunsigned。format length/record/offset/countの符号・単位も原典で確定し、checked演算前にusizeへ丸めない
- original/extended/superとSQLDA package、plain/RLEとold/VLF/variable/array/streamを分ける。未知scalarは安全なspanだけをUnsupportedで保持し、LOCをinteger/binaryへ変換しない
- output marker LOCは親designの明示Unsupported境界。row locatorのremote能力とinput marker locatorの所有は03/04が担う

## テスト方針

独立synthetic bytesとliteral oracleをLinux/Windowsのdefault/client型検査、compiled Node無しPATHで検証する。Java/ACS/Node/実機を通常testへ要求しない。exact empty/境界/short/overlong/overflow、方向・操作を間違えたCP、複数/unknown CP順序、capacity/保持生存/CPU予算、失敗原子性・secret formattingを反証する。

rootはsource固定中に意味変異を直列で適用し、runtime失敗と完全復元後成功を確認する。初稿成功や生存した変異は最終合格へ混ぜず別receiptへ残す。親のnative live/全workspace/GUI統合は子のpure成功で代替しない。

## タスク

- [x] T1: SQL共通request plan/owned requestとreply envelope/ordered CP rangeを実装する。共通header20＋SQL20、長さ/識別/flag/LL-CP/count/不明tailとraw所有・出力preflightを固定し、未対応圧縮は明示拒否する
      対象: 新規`database/wire.rs`と必要時`database/wire/`、既存`tests/numeric_allocation.rs`のobserver再利用、`database/mod.rs`/閉じたerror kind、既存`wire.rs::{Header,FrameView,encode_frame}`のshared count/encode_into核・`cell.rs::RawRegion`の最小crate-private非scalar region admission — 親research A6/A8/F2〜F4/F45、architecture C2/C3
      依存: なし
      AC: AC1, AC2, AC6
- [x] T2: server attributesのset/retrieve要求とreply能力/CCSID/VRM/functional-level/job情報をstrictに解釈するpure codecを実装する。ISO/extended format/true auto-commit等の明示値を持ち、不明属性や元rawを有界保持する
      対象: 新規`database/attributes.rs`、T1 wire owner/plan、既存`tests/numeric_allocation.rs`のobserver再利用 — 親research A8/A9/F5/F8/F11/F25/F38、actual DBSQLAttributesDS/DBReplyServerAttributes、architecture C3
      依存: T1
      AC: AC1, AC2, AC5, AC6
- [x] T3: SqlText/StatementKindとstatement/RPB/descriptor/追加SQLCA/transaction/cancelのoperation別request builderを実装する。short/extended text byte長、strict encoding、opaque名前/handle、countとCP文脈をpreflightし、kind推測やSet/Connection fallbackを作らない
      対象: 新規`database/request.rs`と必要時request配下、T1 plan/T2属性型、既存StrictCodecと`tests/numeric_allocation.rs`のobserver再利用 — 親research A8/A9/F2/F6/F8/F19/F32/F37/F38、actual DBSQLRequestDS/DBSQLRPBDS/DBSQLDescriptorDS、architecture C3
      依存: T1, T2
      AC: AC1, AC2, AC5, AC6
- [x] T4: SQLCA/full・既知short・host class/signed RC、SQLSTATE/ERRD、message/警告とunknownの順序付き有界diagnostic owner/parserを実装する。外部文字/SQLSTATE/causeを暗黙表示せず、主dataと診断を併記できる形にする
      対象: 新規`database/diagnostic.rs`、T1 envelope/T2変換context — 親research A8/F3/F9/F19/F27/F32/F37、actual DBReplySQLCA/DBBaseReplyDS.parse、architecture C3
      依存: T1, T2
      AC: AC1, AC2, AC6
- [x] T5: escape/pair型RLEのcount/encode/decodeとrequest policy/reply envelope結線を実装する。閾値/節約条件・logical CP数を保持し、宣言長一致/全boundary/work/capacity・元rawとexpanded同時保持を検証する。old/VLFは明示Unsupportedのままにする
      対象: 新規`database/rle.rs`/`tests/database_rle.rs`、T1 `wire.rs` request/reply/OwnedRequest、`cell.rs::RawRegion`のprecharged allocate_with核、`mod.rs`、既存`attributes.rs`/`diagnostic.rs`のcurrent physical/logical capとlogical backing参照の最小同期 — 親research A8/F4/F28/F35/F50、actual DataStreamCompression/DBBaseRequestDS.write/DBBaseReplyDS.parse、architecture C3、子decisions D24
      依存: T1, T3
      AC: AC1, AC2, AC6
- [x] T6: original/extended/super metadataとcolumn/marker descriptorの所有・strict mapperを実装する。型/nullable/CCSID/符号付きdimensions/offset/record strideとnames/labelsの有界raw/文字を保持し、SQLDA package/variable/arrayを通常scalarへ混ぜない
      対象: 新規`database/format.rs`と必要時`format/{parse,mapping,text,supplemental}.rs`、`tests/database_format.rs`/`mod.rs`、01`ValueDescriptor/CellDescriptor/NativeScalarMetadata`、T1/T2/T5 — 親research F10/F14/F17/F22/F23/F28/F29/F34/F39/F40/F52、actual DBOriginalDataFormat/DBExtendedDataFormat/DBSuperExtendedDataFormat/SQLDataFactory/DBExtendedColumnDescriptors/DBColumnDescriptorsDataFormat、architecture C4、子decisions D33
      依存: T1, T2, T5
      AC: AC1, AC2, AC3, AC6
- [x] T7: original/extended rowのchecked indicator/data領域と有界row batchをmetadataへ結線する。-1/-2/他signed値、empty/EOF同梱行、unknownの安全span、zero-based column/region-relative offsetを守り、LOCをprivate wire記録としてscalarと区別する
      対象: 新規`database/row.rs`と必要時row配下、`tests/database_row.rs`/`mod.rs`、必要最小private locator記録、T6 DescriptorSet、01`RawRegion/SqlCell`、`cell.rs`のColumns/Markers共有kernelとprivate backing capacity、`limits.rs`のOperationWork累積rows proxy、`wire.rs`のactual backing/CP index現在cap admissionと`format.rs`のsnapshot最小同期 — 親research F10/F17/F18/F19/F27/F28/F31/F44/F54、actual DBOriginalData/DBExtendedData/JDServerRow/JDServerRowCache、architecture C4、子decisions D41
      依存: T1, T5, T6
      AC: AC1, AC2, AC3, AC4, AC6
- [x] T8: marker descriptor/方向とnative入力からoriginal/extended parameter rowをcount/emitするpure契約を実装する。NULL/default/unassigned/output予約とscalar値を別扱いし、nullable/個数/width/型/予算を送信前検査、失敗時出力全不変を検証する。input LOCはprivate wire seam、output marker LOCは明示Unsupportedとする
      対象: 新規`database/binding.rs`と必要配下、`tests/database_binding.rs`/`mod.rs`、`value.rs`のsealed scalar plan/emit共有、`request.rs` typed stride/current caps/private test、`format/mapping.rs` LOC bit-dataと`row.rs` marker方向gate最小同期 — 親research F9/F14/F17/F19/F22/F29/F32/F33/F56/F57、actual AS400JDBCPreparedStatementImpl/SQLDataFactory/scalar getters/JDServerRow/DBOriginalData/DBExtendedData/DBSQLDescriptorDS/DBSQLRequestDS、architecture C3/C4、子decisions D49〜D51
      依存: T3, T6, T7
      AC: AC1, AC2, AC3, AC4, AC6
- [x] T9: LOB read/write/truncate/free用のpure request/replyとunit/offset/length/data領域を実装する。inlineとlocatorを混同せず、ChunkBytes/宣言長・短形/未知prefix・overflowと秘密ownerを検証し、03/04へのnative契約と未確認を記録する
      対象: 新規`database/lob.rs`と必要配下・`tests/database_lob.rs`/mod.rs、T3 RequestPlan/T1 envelope/T6 locator metadata/T7 private記録、境界test/子review/test-result — 親research F11/F15/F17/F20/F24/F25/F28/F30/F31/F33/F60、actual JDLobLocator/DBLobData/DBSQLRequestDS/DBBaseRequestDS/DBBaseReplyDS、architecture C3/C4、子decisions D58
      依存: T1, T3, T5, T6, T7, T8
      AC: AC1, AC2, AC4, AC6
