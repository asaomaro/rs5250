# 構造設計 — TN5250拡張書き込みと能力申告

## アーキテクチャ概要

受信したGDSは既存トランザクションとLedgerを通る。書き込みはWTDの一部として同一表示フレームを変更し、照会は独立に返信を生成する。公開セッションのキューと画面の版を使う。

```mermaid
flowchart TD
    Wire[既存GDSと公開セッション] --> Tx[表示トランザクション]
    Tx --> WTD[WTDと主部の境界]
    WTD --> Data[D9/54の種別と検査]
    Data --> Raw[生のホストバイト列]
    Data --> U16[Unicodeコード単位]
    Raw --> Frame[物理セルと書き込みSBA]
    U16 --> Frame
    Data --> Sense[既存の否定応答]
    Tx --> Query[D9/70とD9/72の要求]
    Query --> Reply[宣言に基づく既存の能力返信]
    Frame --> Public[公開画面]
    Sense --> Wire
    Reply --> Wire
```

## モジュールと境界

- datastream/structured.rs は宣言済みの完全なバイト範囲を保持し、D9/54のフラグを振り分ける。UNSUPPORTEDとプロトコルsenseの混同を避ける。
- D9/54の容量・対応CCSID・物理上限は書き込み前に判断する。EBCDIC本文はwrite.rsのTransparent Dataと同じ生バイト列処理、Unicodeはtext.rsの幅検査・F11の情報保持・put_unicode_unitを使う。
- control.rs::erase_oneが現在の欄の消去を担う。FFWのMDT・バイパスと、DBCSの境界の調整を共有する。書き込みが途中で予算に達した場合の巻き戻しは既存トランザクションに委ねる。
- query_reply.rsとDisplayOptionsの依存方向を維持する。能力を申告する後続workは、実際に動く端末の構成から値を決める。今回の書き込み成功を能動申告の入力にしない。

## データと応答

- D9/54へ渡すのは主部の借用スライス、開始オフセット、書き込み候補のFrame、計数、現在CCSID。短命の補助バッファを追加しない。
- 完全な対応外要求への否定応答は既存のsense効果で返し、切断したレコード・物理境界・情報損失を起こす奇数本文の既存エラー経路と区別する。成功時は公開画面と、次命令が使うSBAを同じ候補から確定する。
- D9/70の既定返信とD9/72の正負の応答をACSの反復記録と照合する。Node.jsを必要としない公開TCPではホストを合成し、版付きの画面と返信を実際に受け取る。

## タスク分割

EBCDICの通常欄、Unicodeのコード単位とsense、能力の試験と親台帳、公開TCPと両OS検証の順で閉じる。
