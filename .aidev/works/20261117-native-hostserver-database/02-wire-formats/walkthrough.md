# レビューガイド: SQL pure wire / metadata / rows

## 変更概要 / 目的

親database workの02は、SQL会話より下のpure codecと保持・作業予算を提供します。statement/LOCのremote所有やsocketを扱う03〜06は未実装です。旧Nodeの公開形式や初回移行を持たず、native値・単位・方向を明示します。

## 重要ポイント

- `RequestPlan`は共通20byte＋SQL template20byteからCPを構成し、count/cap/workを入場後にcaller bufferへ原子的にemitします。`OwnedRequest`はzeroizeとleaseを持ち、correlationの一度限りのpatchを許します
- `ReplyEnvelope`は原物と必要時のRLE expanded backing、順序付きCP indexを保持します。unknown/duplicate/tailを失わず、old/VLFは明示Unsupportedです
- frame/expanded/row/value/chunkのcapは別です。`RawRegion::checked_view_range`はscalar/record両viewの共通入場核で、保持する全allocationの実capacityとview固有のcapを確認します
- metadataはOriginal/Extended/Superの固定/可変領域を検査し、raw型/CCSID/precision/scaleと明示converterを区別します。名前をtyped値へ混ぜません
- rowsは全header/indicator/data spanを先に検査し、-1 NULL / -2 mapping / 他指標を区別します。終端hintと同梱行を併記し、private LOCをremote tokenへ変換しません
- bindingは全fieldの検証済みScalarPlanとemit workを先に揃え、両bufferを変更する前に全容量/予算を確認します。fresh descriptorとpristine出力予約を、受信metadataや通常の空入力と区別します
- LOBはbyte/graphic単位と全体長/実chunkを分け、WriteChunkのFFFF+i32 byte長+bodyを一つのpaid ownerへ置きます。private request factoryはhandleの所有検証を03/04へ委ね、public整数からremote能力を作りません

## 処理フロー

```mermaid
flowchart TD
  Input[明示native入力] --> Bind[binding / scalar plan / WriteChunk]
  Bind --> Req[request builder]
  Req --> Count[RequestPlan count・cap・work]
  Count --> Owned[原子的emit / paid OwnedRequest]
  Raw[paid raw reply] --> Env[ReplyEnvelope / optional RLE expansion]
  Env --> Attr[attributes]
  Env --> Meta[format / DescriptorSet]
  Env --> Diag[diagnostic]
  Env --> Row[row batch / scalar / private LOC]
  Env --> Lob[LOB data / length / unknown]
  Meta --> Row
  Ledger[RetainedLedger / WorkBudget] -.-> Count
  Ledger -.-> Env
  Ledger -.-> Row
  Ledger -.-> Lob
```

各typed consumerは現状それぞれのownerを消費する単独契約です。図の分岐を同一envelopeの複数typed viewが既に同時利用可能という意味に解釈しません。その共有seamと実会話は03で検証します。

## 主要な変更箇所

| 所有元 | 責務 |
|---|---|
| `database/wire.rs` / 共通`wire.rs` | fixed frame / ordered CP / request owner / RLE policy |
| `database/cell.rs` / `limits.rs` | shared backing / view / typed cell / paid headers / 累積予算 |
| `database/attributes.rs` / `request.rs` | 属性とoperation別CPの型付きproducer |
| `database/diagnostic.rs` | host codeとSQLCA/messageの独立・順序付き保持 |
| `database/format.rs`・`database/format/` / `row.rs` | descriptor / raw names / field spans / row batch |
| `database/value.rs` / `binding.rs`・`binding/` | 共通strict scalarとbatch入力の全体入場 |
| `database/lob.rs` | unit / chunk owner / pure request / ordered data-length reply |

## リスク / 確認したい点

正式testは両OS workspace/default/client、Node無しhostserver61bin、Linux Xvfbの5smokeまでです。Source factsと実機receiptは親research、通常検証はtest-result、変更判断はdecisionsを参照します。未知のhost形式・native SQL会話・LOC権限/寿命・stream/tx/cancel・Windows実GUIを、このsliceの成功で補完しません。

特に引継ぎはD17/D22/D57の正式確認、D63のactual backing cap、F59の初回remote unknownとtest-result「未検証の穴」です。副作用完了/cleanup/再利用の判断は後続clientの責務です。
