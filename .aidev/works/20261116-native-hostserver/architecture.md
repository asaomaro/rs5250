# 構造設計: nativeホストサーバー群

## アーキテクチャ概要

`ts5250-hostserver`はbase/EBCDIC/SCSとだけ製品内依存を持ち、TN群・server・desktopを下位依存にしない。crateをservice数だけ増やさず、所有moduleとI/O featureで分離する。現在の6crateにはhostserver実装がない（research F1/internal-anchors）。独立workは同crateの担当領域を実装するものであり、同名のAPIを複製しない。

```mermaid
flowchart TD
  App[T7設定 / T13 server・CLI・MCP] --> Services[hostserver service client]
  Services --> Core[hostserver pure codec / auth / typed values]
  Services --> Transport[hostserver transport TCP/TLS]
  Core --> Base[base / ebcdic]
  Services --> SCS[scs decoder / HTML]
  Transport --> Runtime[Tokio / rustls候補]
```

この図は予定構造。T7/T13の実装済みを意味しない。SCS利用はspoolのconsumerであり、認証/SQL等からdecoderを呼ばない。

## コンポーネント / モジュール

| 領域 | 所有責務 | 境界 |
|---|---|---|
| `wire/` | checked header、LL/CP、borrowed view、bounded encode、共通数値 | 内部。serviceのtemplate/意味/継続完了を一律判断しない |
| `limits.rs` | 共通frame/parameter等の上限とchecked費用 | 単位/寿命は各designで固定。TNのLedgerをimportしない |
| `error.rs` | 固定分類、stage、安全な数値、送信/完了不明 | host本文/credentials/path/queryは汎用Debugへ入れない |
| `auth/` | admission、secret storage、substitute計算、signon codec | pure。env/永続化/GUI/TNを呼ばない |
| `transport/` | TCP/TLS、deadline、DNS、partial I/O、shutdown | I/O feature内。業務操作の自動再送はしない |
| `client/` | mapper/sign-on/service bootstrap、相関と接続状態 | I/O feature内。DDMは専用bootstrapからtransportだけ利用 |
| `program/` | command/program/service-program/PCML/host message | schema解析はpure、callはI/O。PCMLは独立socket serviceではない |
| `database/` | statement/marker/result/値/LOB/transaction/取消 | connectionとhandle世代/完了を所有。workflowに型を複製しない |
| `database/workflow/` | import/batch/plan/cache/capture | SQL clientの実consumer。programが必要な機能のみそのowner利用 |
| `lists/` | QGY object/user/job、list handle/entries/close | program clientのconsumer。handleのdecode/cleanupをspoolへ複製しない |
| `spool/` | QGY一覧とNP/netprint本文、属性/応答/削除、SCS consumer | NP取得費用とSCS decode費用は別。実印刷/PDFはアプリ側 |
| `ifs/` | file/list/path/CCSID/offset/partial/handle close | object名/SQL名とIFS pathを同じ検証に潰さない |
| `data_queue/` | queue属性/peek/consume/write/create/delete/clear | 消費の可能性を完了不明と区別して返す |
| `ddm/` | DSS/専用security/record layout/record operation | 一般host frameを継承しない。既存元機能write/batchを必須にする |

上記pathは予定配置。空の公開moduleを一括生成しない。個別workが原典から具体的な型/codecを確定して実装した段階で公開する。`auth`等の狭いmodule入口を使い、rootで全serviceを再輸出しない。

## インターフェース / データモデル

### PureとI/Oのビルド境界

H0はruntime/socket無しでbuild/test/compiled利用できる。H1でI/O用`client` featureを追加し、既定offとする。`transport/`/実clientはこのfeature下に置く。serviceのpure型/codec/schema/値はI/Oが無くても使えるようにする。SCSもpure既存crateとして直接利用する。

アプリが実clientを使う時は明示的にfeatureを有効にする。feature有無のcompile検証を通常CIへ入れ、pure packageが間接I/Oに依存しないことをdependency treeとsource境界で確認する。実依存version/feature/MSRV/licenseは担当workで根拠を確認しlockへ固定する。Tokio/rustlsはH1の選定候補であり、未検証の全OS適用を断定しない。

### 接続・相関・handle

実clientは1接続につき同時に1操作を所有する形を出発点とする（`&mut self`相当）。同相関の複数返答はserviceが完了を決めるまで順に扱い、件数/累積byteの上限を消費する。上位の同時利用は独立clientで行える。Sourceの無制限reply queueをコピーしない。

statement/LOB/list/file/record等のhandleはservice別の非公開storageを持つ型とし、接続世代に紐付ける。再接続・終了した世代のhandleを新接続へ流さない。具体的borrow方式/registry/close状態・handle数上限はservice designで確定する。host handle番号を公開constructorで任意生成させない。

### 秘密・診断

password/token/seed/機密frameは一般Debug/Display/serdeへ本文を出さず、所有するbufferは消去機構を使って寿命終了時に消す。コピー最小化と消去可能範囲を明記し、caller保持分やOSのコピーまで消去を保証しない。KDF内部状態・crypto key scheduleも依存feature/Dropの実装を確認する。

host診断の内容は明示アクセサからのみ取り出せる型へ置く。エラーの固定表示/分類と、利用側へ必要なhost message/code/SQLSTATEの情報保持を両立する。T13が認証/所有・ログ/応答露出を判断するための操作分類を渡し、libraryからapp principalへ逆依存しない。

## 処理フロー / シーケンス

1. 利用側が明示接続設定・security・有限limits・credentialsを渡す
2. clientがdeadline下で明示port/mapper、TCP、必要ならTLS検証を行う。TLS失敗から平文へfallbackしない
3. 一般hostサービスはsign-on属性/資格認証をpure codec/計算へ渡し、そのservice固有bootstrapを実施する。未知level/不足要素・安全なadmission失敗は要求を送らず固定errorへする
4. DDMは2の後に一般hostの資格認証/7002を必須にせず、EXCSAT/ACCSEC/SECCHKの専用経路へ分岐する。必要な認証metadataの照会と秘密/計算の利用はDDM詳細designで明示し、一般host bootstrapの暗黙の継承にはしない
5. service operationがtyped入力を検証/encodeし、送信段階を記録して送る。返答の相関/形式/予算を検査し、確認済み結果・partial・完了不明を区別する
6. 正常close、host handle cleanup、取消/切断時のローカル消去を行う。主結果とcleanup失敗を別に保持する

```mermaid
stateDiagram-v2
  [*] --> Connecting
  Connecting --> Ready: bootstrap confirmed
  Connecting --> Closed: failed or canceled
  Ready --> InFlight: checked operation
  InFlight --> Ready: complete reply and reusable state
  InFlight --> Closed: canceled / truncated / correlation error
  Ready --> Closed: explicit close
  Closed --> [*]
```

完了不明は`Closed`へ至った操作結果に残る。host側のrollback成功をこの状態図から導かない。host errorでも再利用できるかはservice契約で定める。接続不能や予算超過を空結果へしない。

## 設計判断

- 独立work群＋最後の統合を採用。D2の通り各serviceの詳細researchを省かず、全体設計から未確認wireを推測しない
- 1 crate/module所有を採用。将来のcaller要件が無いまま共通transport crateを作らず、TN同位を守る。後に実callerが揃い抽出する場合は別の構造判断を残す
- H1はI/O機構を所有し、host認証/接続とアプリ認証/秘密保存は混ぜない。既存server/desktopのprobe基盤へこの時点でhost credentialsを埋め込まない
- H3が値/LOB/transactionを所有し、H4はworkflowに限定。H5がQGY handleを所有しH6で利用する。serviceごとに同じcodec/型を作り直さない
- DDMのDSS/securityは専用にする。I/O/秘密を共有できることを一般host protocolの共通性へ読み替えない

## tasksへの申し送り

独立workのscopeと依存はdesign H0–H9表を起点に凍結する。H4を単一taskへするならprogram経由の可能性を含めH2/H3を先行させ、後から未宣言依存を持ち込まない。全機能台帳・共通契約の凍結を最初のreview可能なtask/commitとし、H0以降は各独立full workのdeliverを確認してから親taskをチェックする。最後に全体build/通常試験/Node無し/横断の秘密・資源・取消・handle/実機receipt/handoffを統合検証する。

新workのslugと作成日は実作成時にCLIで確定する。親taskの完了と独立workの完了を混同しない。H0/H1終了を親T11完了へ昇格させない。GUI保留のdisplay-input workは本workの前提にしない。
