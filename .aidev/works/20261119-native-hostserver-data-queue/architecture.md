# 構造設計 — IBM i データ待ち行列

## 構成と責務

| 所在 | 責務 |
|---|---|
| `crates/hostserver/src/data_queue` | 行列名、順序とキー長、キー・検索・待機、作成指定、属性とエントリー。公開データは明示して借用する |
| `data_queue/wire` | 交換、属性と共通応答、参照と消費、変更の要求と返信。既存ヘッダー・LL/CP検査とEBCDIC変換を使う |
| `client/data_queue.rs` | 認証済み接続からの初期交換、操作ごとの絶対期限と単発の相関、公開結果、会話の返却・退役 |
| `client/connection.rs` | Data Queue接続の移譲と物理上限。既存 `FramedConnection` と `Exchange` がソケット、取消、相関と受信を保有する |
| 既存Program probeとPythonハーネス | Node.js無しの公開入口起動。認証済み一時ライブラリーに限定した不在・peek、固定レシート、同じOSの子、反復停止 |

```mermaid
flowchart LR
  Caller["Rustの呼出側"] --> Session["DataQueueClient"]
  Types["明示の名前・操作設定"] --> Session
  Session --> Wire["Data Queue wire"]
  Wire --> Shared["既存のフレームとEBCDIC"]
  Session --> Socket["FramedConnection / Exchange"]
  Socket --> Host["認証済みData Queueサービス"]
```

## 状態と所有

認証済みの `Connection` はData Queue専用サービスかを確認して消費する。ローカルのフレーム・CP上限を狭め、交換を確認した会話だけを返す。名前用CCSIDの設定は初期化で検査し、接続メタデータと本文の生バイトは別に扱う。

操作ごとに入力から固定フレームを組み立ててからソケットを渡す。Data Queueのキュー単位の属性は呼出側へ返し、変更された行列のキャッシュとして維持しない。キーの定義との個別の照合はホストが行う。型で確定している最大量、キーの有無、待機と操作意図は送信前に検査する。

受信は一つの `Exchange` が所有する。受理した1つの終端を型付けし、絶対期限を検査してから、既知の正常または再利用可能な拒否の会話を返す。結果不明や取消の状態ではスコープ終了でソケットを落とす。ローカルcloseの結果と業務操作の結果は別である。

```mermaid
sequenceDiagram
  participant App as 呼出側
  participant DQ as DataQueueClient
  participant IBM as 認証済みサービス
  App->>DQ: 属性、peek、receive、明示変更
  DQ->>DQ: 一つの絶対期限、入力とフレームの検査
  DQ->>IBM: 1回の要求
  IBM-->>DQ: 相関した1個の返信または通信断
  DQ->>DQ: 長さ・文脈・CP・期限の判定
  alt 適合した返信で会話継続可
    DQ->>DQ: ソケットを返却
  else 未確認または会話不可
    DQ->>DQ: ローカル接続を退役
  end
  DQ-->>App: 確認済みの値または送達と原因
```

## 依存と分解

公開型の既定ビルドはI/O非依存とする。接続と編成は任意の `client` featureの内部に置く。FileやPrintの固有型からは独立し、共通フレーム所有者、既存名、秘匿バッファだけを直接参照する。タスクは初期交換、属性・共通判定、参照／消費、各変更、コンパイル済み検証を順に積む。共通応答の構造検査と再利用判定は、属性から変更まで同じ実装を使う。
