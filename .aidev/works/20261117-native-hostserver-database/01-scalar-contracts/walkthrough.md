# レビューガイド: SQL scalarと共有数値・予算契約

## 変更概要 / 目的

Node互換や移行入口を持たない新規Rust SQLのpure基盤。Program/CL/PCMLが持っていたexact decimalをnumericへ移し、その一つの核と既存StrictCodecをSQL scalarの新ownerが使う。SQL会話/remote LOC/transaction/UI公開は後続子の責務。

## 重要ポイント

- `numeric.rs:47`のDecimal/`numeric.rs:142`のDecimalTypeが数値所有/packed/zonedのowner。Program固有ValueTypeとlimitsはProgramへ残し、各consumerは所有元を直接参照する。旧program::values::Decimal aliasは無い
- `database/limits.rs:108`は検証済みpolicy、`:190`のledger/非Clone leaseが保持を計上し、`:412`のWorkBudgetは解放で戻らない累積workを管理する。fixed owner/Arc/control costは論理課金モデルでありallocator/RSS/OS内部の完全制御ではない
- `database/value.rs:72`のdescriptorはexact width/signed precision/scale/codecを持つ。integer unscaled/float raw bits、decimal sign/scale/negative zero、prefixのbyte/2byte unit、固定padding、日時hour24/fraction12を勝手に正規化しない
- `database/value.rs:667`のSqlValueは秘密を保持する独立owner。rawとtypedが両方生存すれば両方を計上し、明示borrow以外へ本文を出さない。入力NULLはvalue型だが、descriptorはpayloadを作らず拒否し、後続bindingがindicator/nullable検査を担う
- `database/cell.rs:52`はraw backingとview、`:272`はsealed cell、`:400`はbounded container。full backingはFrame/Expanded/Row capを明示選択し、view/cellはValueBytesで制限。02がrow stride/RowBytesを別に検査する
- Span/column/capを検査した後にindicatorを判別する。-1 NULL/-2 MappingError/他はknown又はUnsupported、元i16を保持する。未知型/CCSIDと変換失敗をNULLへ補完しない

## 処理フロー

```mermaid
flowchart TD
  C[SqlCells: Vec容量とlease] --> S[SqlCell: 分類とheader lease]
  S -->|Valueの場合| V[SqlValue: typed payloadとlease]
  S --> R[RawRegion: checked rangeとview lease]
  R --> B[Arc backing: raw bytesと一つのpayload lease]
  D[ValueDescriptor: strict preflight] -.-> V
  W[Operation / Execution / Session work] -. admission .-> C
  W -. admission .-> R
  W -. count / emit .-> V
```

各ownerのDropは秘密payload/子ownerを先に処分し、その後保持leaseを返す。raw backingは最後のArcまで生存し、空viewもheader/entryを支払う。borrow後の外部copyや外部containerの全消去までは保証しない。

## 02への手渡しと確認済み範囲

02はwire format/metadataを検証してValueDescriptor又は固定NativeScalarMetadataへ明示mapし、region-relative offsetとzero-based columnを渡す。raw spanが安全に分割できない未知metadataはUnsupported cellへ押し込まず失敗させる。LOCを通常の整数/binaryへ誤変換しない。

両OS full package361/508と同52成果物Node無し508、doc19、既存5smokeを確認した。Source pure/liveは原典事実の根拠でありnative SQL接続成功ではない。native client/format/fetch/LOB/transaction/cancel、親の安全実機/全workspace/Windows GUIは未完了。正確な結果と保証外はtest-result.md、訂正と選択はdecisions.mdを参照する。
