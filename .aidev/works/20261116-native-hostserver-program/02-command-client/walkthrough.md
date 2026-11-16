# レビューガイド: native CommandClient / service consumer

## 変更概要 / 目的

認証済みのCommand接続をcommand/program/serviceの実consumerへ移す。pureなQZRUCLSP planと通常program replyを共有し、host応答の保持と接続再利用、型解釈失敗、送信後の完了不明を分ける。Parent T2のsliceであり、定義/queue/PCML/新probe/安全実機の統合は後続である。

## 重要ポイント

- T1のeffective frame capは既存transport上限以下。T3は同じ値をpure preflightへ渡し、送信前の入力拒否をlease後のclosed errorへ変えない
- call_serviceのreply mappingはServiceReplyPlanが単一所有する。通常decoderへborrowしてからtyped decodeへconsumeし、名前/入力/whole rawをcloneしない
- Readyのtakeはpreflight成功後。outer guardを同期decode/型解釈/最後の期限確認まで保持し、途中drop/取消/期限ではsocketを捨てる
- Inputは未送信/既存owner不変。構造不正や会話の期限/限度はclosed error。有効terminalはraw＋Ready/Closedで返し、型だけの失敗でもrawを残す
- ReplyReceivedはdecode成功後のみ。明示closeは自身のdeliveryを保ち、過去の認証replyを引き継がない。EndJobはraw0/no-ACK

## 処理フロー

```mermaid
flowchart TD
    A[認証済みConnection] --> B[open属性: normal counter]
    B --> C[ReadyCommand]
    C --> D[全入力と予算のpreflight]
    D -->|Input拒否: stream/counter不変| C
    D --> E[guard.take: public ownerはNone]
    E --> F[bind / send / terminal decode]
    F -->|I/O・構造・限度・期限| G[Closed error]
    F --> H[raw保持 / service型解釈]
    H -->|fatal・未知・Unsupported| I[raw付きClosed結果]
    H -->|有効wire・同期限内| J[最後の期限確認とguard.finish]
    J --> C
```

typed幅の失敗やAPI拒否は業務成功と区別し、有効wireの再利用可否を別に保持する。同期CPU中の即時preemptionは保証せず、遅い完了後のReady復帰を拒否する。

## 主要な変更箇所

- crates/hostserver/src/client/connection.rs:201 — 認証version/metadata/close timeout/effective capとsocketのcrate内所有移譲
- crates/hostserver/src/program/service.rs:267 — 7prefix/Output専用/引数能力/全予算のprepare。:87のreply planがraw/typed解釈を担う
- crates/hostserver/src/client/command.rs:219 — 属性openとparsed OpenError。:315は未poll消去を含むcommand、:341/365は通常program/service
- crates/hostserver/src/client/command.rs:451 — outer OperationGuardと共通execute。:521はservice型解釈と同deadlineの最後の復帰
- crates/hostserver/tests/client_command.rs — 公開認証peer経由の再利用・raw・部分I/O・古い相関・文字消去
- docs/reference/native-hostserver-client.md / native-program-values.md — 実API、disposition/delivery、ABIと保証限界

## リスク / 確認したい点

余分な旧返信の検出時には次要求が送信済みになり得て、TCP resetではpeer到達を失うこともある。PossiblySentから未実行を推定せず、再送しない。Windows OS-origin stallとmacOS実機は未確認。52の個別変異実行は独立不変条件の数ではなく、両OS/Node無しの件数も合算しない。実機の標準consumerと全子結合は親統合で閉じる。
