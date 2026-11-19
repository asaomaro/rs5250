# 構造設計 — TN5250プリンターセッション

```mermaid
flowchart TD
    App[アプリの公開PrinterSession] --> Owner[1接続のプリンター所有タスク]
    Owner --> Wire[TelnetEngineとTransport]
    Owner --> Data[プリンターGDSとジョブ状態]
    Owner --> Convert[完了帳票のSCS/HPT処理]
    Convert --> Decoder[1接続のScsDecoder]
    Owner --> Publish[有限の出力キューと最新の状態]
```

## モジュールと契約

| モジュール | 所有するもの |
|---|---|
| `printer/core.rs` | 完全なGDSの開始、装置候補、応答とジョブ結合。I/O・出力先・アプリ状態は他の所有者が担当 |
| `printer/job.rs` | 完結理由、Raw/SCS、1接続分のSCS状態、途中末尾を報告する復号結果、秘匿済みのDebug |
| `printer/connection.rs` | 直接ソケット、Telnetの申告、開始と部分受信期限、認証providerとプリンターGDSへの搬送 |
| `printer/client.rs` | 公開設定、出力待ちの操作権、受信の順序、停止、発行の境界と応答確認 |

純粋なプリンターGDSの所有は既存の `protocol/gds.rs::parse_record` から受け取る。大きなジョブのために、受信側と公開側で別コピーを作らず所有を引き渡す。ScsDecoderの予算はプリンターの受信上限に加えて適用する。SCS依存を明示featureだけで追加し、表示の既定を保持する。`client` の `Transport` / `Authentication` / `TelnetEngine` を用い、用途固有の応答や終端を共通の型へ押し込まない。

## 所有と時系列

```mermaid
stateDiagram-v2
    [*] --> Starting
    Starting --> Ready: 診断なしまたは対応した開始コード
    Starting --> Starting: 同じ接続での装置再候補
    Ready --> Collecting: 受理したデータ
    Collecting --> Ready: CLEARまたは即時モードEOJ
    Collecting --> WaitingForOutput: 保留モードEOJと公開枠
    WaitingForOutput --> Ready: 出力判断の受理と返信のflush
    Starting --> Closed: 起動失敗または停止
    Ready --> Closed: 通信失敗または停止
    Collecting --> Closed: 通信失敗または停止
    WaitingForOutput --> Closed: EOF・期限・停止・書き込み失敗
```

一つのジョブ番号を接続の同一性と組み合わせる。利用側への操作権は会話の内部で一回だけ受理する。ネットワークからの新しい入力とアプリの出力判断は同じ所有者だけが進める。所有者が操作権を使い切った時点を受理とし、更新後に出力判断と応答の送信結果を別々に返す。停止理由の公開を受理済み判断の結果より先に行う。書き込みで確定した結果を、同じ受信分の後続失敗時も保つ。

出力の保留中はTelnetの入力解析だけを進め、得られたイベントを元のバッチの末尾に足す。既に処理した命令を取り直さず、GDSその他のイベントの実行・返信は止める。入力量と保留イベントを有界に保持し、EOF、期限、停止を観測する。WrittenとCancelはそれぞれ保留元のNO_ERRORをflushし、その後に解析済みの末尾から順に再開する。会話が閉じれば保留済みデータと未使用の操作権を無効にする。

公開側は出力の有限キューと最新状態を分ける。キューに移した帳票は利用側が所有し、会話内の履歴には積まない。応答を出す前に公開枠を予約する。停止時の最新状態には未確定の操作権を残さない。

## タスク間の契約

1. 原典と数値比較でGDSとジョブの境界を検証する。
2. 完結理由とSCS/HPTを公開可能な型にまとめ、接続ごとのSCS状態と制限を検証する。
3. 同じwireと直接通信路にプリンター宣言・開始・終端を結ぶ。
4. 公開入口・応答保留と取消・終了の持ち主を実装する。
5. 両OSの合成対向と条件の揃った実機、公開手順を検証する。
