# 設計: program consumerを支える所有と依存

## アーキテクチャ概要

設計の所有境界はpure program、pure strict text、任意clientの3つ。既存のH1 transportを分岐/複製しない。事実の出所はdesign「依拠する既存の事実」とresearch A1..A10/F1..F21/L1..L10/N1..N7/P1。以下は追加する構造であり、未実装を既存の事実として扱わない。

```mermaid
flowchart TD
  API[利用側の明示呼出し] --> CC[client CommandClient]
  CC --> COM[client内部の共通program実行]
  CC --> DEF[program definition と CL]
  CC --> MQ[program message_queue]
  CC --> PC[program pcml]
  CC --> SP[program service]
  DEF --> PLAN[program wire と値plan]
  MQ --> PLAN
  PC --> PLAN
  SP --> PLAN
  PLAN --> TXT[ebcdic strict count と emit]
  PLAN --> CODEC[既存wire と SecretBytes]
  COM --> PLAN
  COM --> LEASE[H1 FramedConnection と Exchange]
  LEASE --> NET[H1 transport DNS TCP TLS]
```

pure側からclient/Tokio/networkへの辺は無い。client feature無しでもprogram/PCML/CL/strict textを使える。hostserverはebcdicを直接path依存し、ebcdicはhostserver/baseのsecret型やI/Oへ依存しない。quick-xml0.42.0/default-features=[]はhostserverのpure XML処理だけで使う。

## コンポーネント / モジュール

- C1 `ebcdic::strict`: CCSIDのstrict validation/必要長/count/emit。caller sliceを受ける。UTF/BOM/NEL/shift/未定義pair/往復Unicodeを検査し、通常のtext APIの正規化方針とは分離する。表・scalar変換のownerをcodecから複製しない
- C2 `program::{error,limits,names}`: 固定分類、budget、用途付き名前/能力。副作用やsecret本文を含むerror source無し
- C3 `program::{rle,wire,messages}`: count/emit要求、種類ごとのterminal返信、raw range所有、圧縮と診断。generic FramedConnectionへTLV仮定を追加しない
- C4 `program::values`: Secret value、整数/63桁decimal/float bits/固定text。byte幅と意味を別検査し、raw ownerをtyped値で置換しない
- C5 `program::service`: QZRUCLSP ABI planと結果解釈。認証/socketを持たない
- C6 `program::{xml,definition,cl}`: bounded UTF8 XMLとCDML tree、型に基づくCL構築。既定の省略と未知条件のUnsupportedを保持する
- C7 `program::message_queue`: QMHRCVM plan/RCVM0200範囲/empty/partial/actionとkey validity。送信は共通program ownerに委譲する
- C8 `program::pcml::{parse,compile,layout,value}`: grammar→解決済みschema→能力付きplan→原子的な結果値。共通XML/値/通常program/service planを使う
- C9 `client::command`: Connectionを消費して属性を交換、各public async APIと会話全体のguardを所有。program consumerのpure planを共通のexecute内部関数へ渡す
- C10 既存`client::{bootstrap,connection,error}`: 認証versionの引渡し、所有分解、phase追加、閉じたClientError。公開raw streamや任意送信入口は増やさない

## インターフェース / データモデル

### 一回の通信要求

pure planは名前/全引数/能力/予算/文字を検査してから`PreparedRequest`へ変換する。これは完全な領域を先に確保・emitした消去所有frame（相関だけ未bind）と、返信解釈に必要な非本文metadataを持つ。`bind(correlation)`は4byteの相関を書いて既存SecretBytesへ所有移譲するだけで、追加alloc/値変換/意味検査をしない。

H1 `begin_exchange`のfactoryは`Ok(prepared.bind(correlation))`を返せるため、既存factoryのerror型をprogram都合で一般化しない。prepare失敗はまだstreamをleaseしていない。送信が始まれば元Parameter/input valueの所有はdropし、reply待ちのために秘密入力を保持しない。

`CallReply`がframe SecretBytes/record ranges/展開owner/messages/未知tailを持つ。rangeは常にそのowner内で検査する。異なるframeのrangeを持ち回さない。decoderが持つtyped情報は数値fieldまたはownerへのrange。明示`expose_*`以外へ本文を出さない。

### errorと接続状態

`ProgramError`はpureな固定分類と必要なindexだけ。新しい`OperationError`は`Input(ProgramError)`と`Conversation(ClientError)`を区別する。Inputは接続状態を「変更していない」、ConversationはClosedである。H1 ClientErrorの「全てclosed」契約を、preflight errorに流用して嘘にしない。host拒否はCallReply/API resultへ入り、一般のtransport errorへ丸めない。

designのCompletedHostは「terminal host replyを解釈できた」という結果側のcompletion metadataであり、procedureの業務成功ではない。H1のDelivery::ReplyReceivedを改名せず再利用する。取消後や送信後IO errorはPossiblySentのままで、remote完了を確定しない。

### 認証済みConnectionからの移譲

bootstrapで既に必須取得したversionをConnectionへ保存する。`Connection`のcrate内限定のconsume関数はserviceを検査し、FramedConnection/version/close timeoutをCommandClientへ移譲する。wrong serviceはsocketを返さず閉じて固定error。認証credentials/seedは受け取らない。serverCCSID/DSはCOMMAND属性replyから保存し、program能力を認証versionと合成する。

### 会話全体の取消guard

CommandClientは`Option<ReadyCommand>`を持つ。ReadyCommandにはFramedConnection/能力/options/接続内definition cacheを置く。public操作のpreflight後、`OperationGuard<'a>`がReadyCommandをtakeして一時所有し、元clientはNoneになる。guardの中でH1 Exchangeを使い、全内部呼出し/全decode/最終deadline検査が完了したときだけ`finish`でReadyCommandを返す。

guardをDropすれば内部streamもdropする。したがってQCDRCMDDのsize/full間、PCMLのreply受信後/typed decode前など、個々のExchangeをまたぐ取消でも接続が健康に見える経路が無い。detach task/Dropでの再送/cleanupコマンドは作らない。正常host拒否やrawを保持したtyped value failureは、期限内に全wireを消費した場合に限りfinish可能。

### XML/値/graph

XML入力全体とinit/default/valueは消去owner。ReaderはUTF8 borrowを使う。固定grammar tagはenumへ変換し、attribute値のunescapeは出力予算を先に数え、native zeroizing領域へemitする。raw XMLをString cloneして一括公開しない。quick-xmlの内部tag名copy/allocator/OS/callerコピーは保証外と文書化する。

PCML compile結果はnode arenaと参照node index/edge、struct展開/array次元、parseorderと依存順、Sourceの能力条件を持つ。max辺/node/depthを先に検査し、実行時に文字列で再探索しない。structの循環と値依存の循環は別に検査する。入力layoutはprepare時に確定、返却layoutは明示した順序と既に検査済みのint出力から解決する。未解決/負値/overflow/範囲外で値公開を止める。

値treeはnative enum/配列/構造のindexと消去owner。typed公開は全て解けた後だけ。`DecodedCall { reply, value_result }`はraw返信の保持と値失敗を同時に表現でき、rawが必要なcallerに再実行を要求しない。

### 定義再利用

cacheはReadyCommandの中だけ。keyは完全な要求targetと保存時のCCSID/VRM/DS。library search tokenも異なるkeyとして扱う。XML総量/件数は先行検査する。既定Refresh、明示ReuseSnapshotと結果のcached表示で「現在のhost定義」と混同しない。全business要求を送信する直前にinvalidateし、retrieve_definition内部のsize/fullによるinvalidate後、正常に得た定義だけ最後に格納する。pure parse/buildはこのinvalidateに影響されず、owned definition snapshotを再利用できる。

## 処理フロー / シーケンス

```mermaid
sequenceDiagram
  participant Caller
  participant CC as CommandClient
  participant Guard as OperationGuard
  participant Pure as program plan/codec
  participant H1 as H1 Exchange
  Caller->>CC: 明示入力とdeadline付き操作
  CC->>Pure: 全input/予算/値のpreflightとframe予約
  Pure-->>CC: PreparedRequestまたはInput error
  CC->>Guard: ReadyCommandをtake
  Guard->>H1: 通常counterでbind/send
  H1-->>Guard: terminal frame（取消/異常ならstream close）
  Guard->>Pure: raw/ranges/typed結果を検査
  Pure-->>Guard: replyと値結果
  Guard->>CC: 最終deadline確認後だけfinish
  CC-->>Caller: raw保持結果、host拒否または固定closed error
```

definitionはこの同じGuard/deadline内で2回の通常program要求。serviceは1回のQZRUCLSP program要求。queueは1回のQMHRCVMでwait/actionをhostへ明示。PCMLは準備した通常programまたはservice planを同じ経路に流す。通信回数をconsumerが自動で増やさない。

## 設計判断

rawとtypedを分けるのは、RLEの宣言容量/実展開長、unknown tail、message keyの有効性、数値/文字表現を落とさないため。IO層からtyped値失敗を全部malformedとする案は、正当なraw返信を捨てて再呼出しを誘発するので採らない。逆にwire破損をtyped errorに埋めてstreamを再利用する案も採らない。

一個の大きいprogram moduleではparser/ABI/socket/状態の所有が混ざるため、pure planとI/O統括を分ける。HTTP/MCP/永続設定/GUIをここへ結線せず、後続workが新規native public APIを使う。複数socketや未認証raw transportのショートカットは作らない。

## tasksへの申し送り

strict text、基礎値/RLE、request codec、reply/message codec、client bridge、各consumer、PCML schema→layout→client、compiled probe、横断失敗、全OS/live/docsの順で、常にproducerを検証/commitしてからconsumerへ進む。pure Source数値oracleの所有を一つにし、各taskでvendor/Node/Java/liveを通常テストへ引き込まない。公開型を後から旧API風に再輸出しない。

Windows/Linuxの各task実行と最終workspace/Node無し/GUI回帰はroot、原典・実機もroot。内部Rustのauthor/独立点検は委譲可能、同時Cargoと同時mutationはしない。新規taskごとの独立点検/strict/local commitに加え、consumerが揃った後のcross点検、正式test/review/deliverを行う。
