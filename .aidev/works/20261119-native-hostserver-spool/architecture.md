# 構造 — IBM iのスプール一覧と本文取得

## 責務と依存

```mermaid
flowchart LR
  Caller[利用側] --> Cmd[CommandClient]
  Caller --> Print[PrintClient]
  Cmd --> QGY[既存QGY一覧の所有]
  QGY --> Format[スプールの型と行]
  Print --> NetWire[NetPrintの要求と返信]
  Print --> Framed[既存の認証済みPrint接続とフレーム]
  NetWire --> Format
  Print --> Result[本文と取得・閉鎖の結果]
  Result --> SCS[既存のSCS復号]
```

| 場所 | 責務 |
|---|---|
| `crates/hostserver/src/spool/mod.rs` 以下 | 強い対象ID、行、型付き条件、本文形式と取得結果の純粋型。日時・文字列・数値の検証 |
| `lists/wire/spool.rs` と `client/command/lists.rs` | OSPF0100とOSPL0300の結線。既存の `query_list`、Programの送受信、続き・閉鎖と予算を共用 |
| `spool/print_wire.rs` 下 | NetPrintのテンプレート、CP、属性型、固定要求の組み立てと返信の構造検査。Tokioや接続を参照しない |
| `client/connection.rs` | `Service::Print` の型付き消費移譲。認証済みフレームと有効な容量・閉鎖期限を渡す |
| `client/print.rs` 以下 | 認証済みPrintの所有、初期属性、明示操作と結果。本文は `print/transfer.rs`、応答と削除は `print/message.rs` |
| `ts5250-scs` | 既存の独立した復号。受信済みのSCSに適用する。IO・スプールAPIを参照しない |
| `crates/hostserver/tests`、`examples` と `scripts` | 両OSで実行する固定対向、認証付きの読み取り専用実機入口、出力の閉じた契約 |

一覧のソケットは既存Commandが所有し、Printのソケットと共有しない。両者の公開値が共有するものは呼出し側が渡す完全修飾 `SpoolId`。Connectionと `FramedConnection` が接続・相関・フレーム上限を管理し、別の元データ割当てや再接続を用意しない。型とwire解析は接続へ依存しない。純粋なSCS依存を追加し、接続入口は既存 `client` featureでのみ提供する。

## Printの所有と結果

- Print開始時は既存の接続をサービス種類で照合し、最大256 KiBのフレーム上限まで下げる。共通wireの `FrameView` と checked LL/CP、既存 `Deadline`、`FramedConnection::begin_exchange`／`Exchange::next_frame` を利用する。各操作は終端までシーケンスを所有する。アクションと送達結果はPrintの固定分類と既存の `Delivery` を併用する。
- 開設できた `PrintClient` が1個のsocketを所有する。初期交渉で受理した変換器を保持する。処理中はガードがsocketを取り出し、健全な終端と後片付けが確認できたときだけ戻す。途中frameや後続フラグの立ったframeはCPを処理する前に閉じる。既知の業務拒否は送達とホスト戻り値を保持し、完全な処理からのみ次の要求へ進める。
- 本文の `OpenHandle` はガード内だけに保持する。開設を送信しなかった場合、開設を送信したがハンドルを確定できない場合、確認済みハンドルで閉鎖が拒否された場合、閉鎖の肯定をそれぞれ区別。受信済み本文は消去可能バッファに所有し、閉鎖と別に返す。本文や診断は明示アクセサが必要。アプリ向けの状態はEOF・部分・拒否・不明を保つ。
- メッセージの `WaitingMessage` は取得済みハンドルと同じ `PrintClient` の排他借用を所有する。応答操作が借用を消費するので、同じハンドルでの二回目の送信、別接続への移動はできない。返信用の配列・文字コードを検査してから送る。削除は完全修飾ID付きで明示した一度の要求。確定応答以外から完了を推定しない。

## 取得の順序

```mermaid
sequenceDiagram
  Caller->>Print: 完全修飾ID、取得上限
  Print->>Host: OPEN、非変換
  Host-->>Print: 受理済みハンドル
  Print->>Host: 同じIDの属性
  Host-->>Print: 形式、長さの属性、作成ジョブCCSID
  loop 残る上限と期限内
    Print->>Host: 同じハンドルのREAD
    Host-->>Print: 有効なデータ、EOF、または失敗
  end
  opt 確認済みハンドル、利用可能な会話と期限
    Print->>Host: 一度のCLOSE
    Host-->>Print: 閉鎖結果
  end
  Print-->>Caller: 確定済み受信、終端、閉鎖
  Caller->>SCS: SCS形式・EOF確認済みの本文と文字コード
```

本文の上限、要求の個数、wire送受信長と絶対期限を独立に数える。連続でバイトが返る場合にも接続の寿命を使い尽くさない。ボディ予算ちょうどのEOF確認は1バイト要求までで、余分データを保持しない。別枠の閉鎖は同じdeadlineを共有する。利用者がSCSを呼ぶときは復号側の別予算を持ち、接続処理がSCSの空や途中を生成したことにはしない。

## 分割と検証の受け渡し

最初に一覧の強いIDと既存QGYを結線し、次にNetPrintのwire・移譲・初期属性を完成させる。本文・属性・SCSを実際の入口に結線した後、明示応答と削除を追加する。最後にアプリから独立したNode.js無しの検証用実行と、同じユーザーに限定した実機比較を行う。各タスクで両OSの対象試験、独立点検、ローカルコミットを終える。上位の操作の認可、表示、物理印刷、配布はそれぞれの後続作業の境界。
