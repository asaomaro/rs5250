# 構造 — IBM iのオブジェクト・ユーザー・ジョブ一覧

## 概要

既存のProgramと認証済みCommandの上で、一覧の要求・行の純粋な解釈と、同じ会話での取得・閉鎖を分ける。公開入口は3つの型付き一覧で、スプール一覧は共通の取得を当crate内で利用する。

```mermaid
flowchart LR
    User[利用側] --> Client[CommandClient]
    Client --> List[一覧全体の処理]
    List --> Guard[OperationGuard]
    List --> Formats[対象条件・一覧情報・型付き行]
    Guard --> Program[Programの要求と返信]
    Program --> Host[Command会話]
    Formats --> Codec[既存の名前とEBCDIC]
    Spool[後続のスプール一覧] --> List
```

## モジュールと責務

| 場所 | 責務 |
|---|---|
| `crates/hostserver/src/lists/mod.rs` | Object／User／Jobの条件と行、最大件数とページサイズの公開面 |
| `crates/hostserver/src/lists` の純粋モジュール | QGYの固定要求、返却引数の指定、80バイトと3つの固定幅、CCSID、エラー引数の検査。既存のProgramパラメーター・予算を使用 |
| `crates/hostserver/src/client/command/lists.rs` | 3つの公開入口と取得・閉鎖結果。Programの接続エラー型をここで再利用する。一覧の同じCommand会話、対象ジョブ確認、期限・呼出し全体のバイト予算、取得ページと閉鎖 |
| `crates/hostserver/src/client/command.rs` | `OperationGuard` とProgramの送受信の所有元。必要な接続情報は子モジュールから参照 |
| `crates/hostserver/tests`、`examples`、`scripts` | 純粋な入力、TCP対向、Node.js無しの実行、同じ口での許可された読み取り実機 |

`lists` はTokioや接続を import しない。`client` featureでだけ `CommandClient` の操作を提供する。`lists` 側から`client`を参照しない。閉鎖に使うハンドルは処理内の4バイトで、公開の継続キーやセッションストアを作らない。後続のSpoolはパケットと閉鎖の実装を複製せず、対象別の要求と行の解釈を渡す。

## データと所有境界

- 型付き条件は、名前・種別の固定幅、単一・末尾パターン・全件の選択、グループとメンバーの対応、ジョブの6桁を送信前に検証する。公開の一覧オプションは取得上限1〜4096、1ページ1〜128。既定は取得200、ページ128。件数や文字列から直接可変長のホスト命令を受け取らない。
- 対象ごとの要求が対象プログラム、行幅、一覧情報とエラー引数の番号を持つ。明示した3種類はオブジェクト36、ユーザー228、ジョブ60。`CallReply::output` の引数番号と受理済みデータから構造を検査する。固定のエラー引数8バイトと同時に成功を確認する。
- client側の公開結果は `ListResult<T>` として、確定済み行、`ListCompletion`、`ListCleanup` を渡す。取得失敗時は分類・送達状況・必要な明示アクセサの診断を保持する。行の一時領域はページを丸ごと検査してから結果へ加える。秘匿のため一般表示は包括的な固定概要にする。
- 実行時に保持する所有は `OperationGuard` 一つ。開設応答を検証して確定したハンドルだけを保持する。開設が未送信なら `NoList`、開設が送達された可能性がありハンドルを確認できなければ `Unknown`。既知のハンドルがあり、そのまま再利用可能な会話で閉鎖を送ったときは、APIの肯定応答、失敗、不明をそれぞれ区別する。
- `ProgramLimits::TotalBytes` をその都度のProgramが守り、主経路は別の累積カウンターで送信前フレームと受理応答を計測する。受信の物理上限は既存のフレームとProgram decoder。累積を超えた最後のフレームの行は採用しない。別枠の固定閉鎖コマンドを一度認め、絶対期限は全操作で共有する。

## 処理の順序

```mermaid
sequenceDiagram
    participant U as 利用側
    participant C as CommandClient
    participant O as OperationGuard
    participant H as IBM i
    U->>C: 条件と上限
    C->>O: 接続を一時取得
    opt 現在のジョブを選ぶ
        O->>H: QUSRJOBI
        H-->>O: 26バイトの現在ジョブ
    end
    O->>H: 対象を開設、レシーバー長0
    H-->>O: 一覧情報、APIエラー引数
    loop 構築中かつ期限と回数内
        O->>H: QGYGTLE(0,0)
        H-->>O: 構築状態
    end
    loop 完了一覧・上限の範囲のページ
        O->>H: QGYGTLE(行数,先頭)
        H-->>O: 一覧情報と検証対象ページ
    end
    opt 既知のハンドル、利用可能な会話と期限
        O->>H: QGYCLST
        H-->>O: 検証したAPI応答
    end
    O-->>C: 確定済み行と終端・閉鎖の状態
    C-->>U: 一覧の結果
```

会話を戻すのは、一覧をまだ送っていない健全な状態、または一覧の閉鎖が確認できて健全な状態に限る。閉鎖が未確認、通信や相関エラー、待機や取得中のfuture破棄ならガードがローカル接続を解放する。遠隔の終了は既存の送達結果の範囲で扱う。開設以後は結果が不明な要求を再送しない。

## 判断と作業分解

一つの一覧をページごとに独立した公開手続きへ分けると、処理を放棄した側がハンドルの寿命を管理する必要が生じる。まとまった問い合わせが閉鎖まで所有する形を採用する。純粋の固定条件と情報、行の変換と要求、会話の動作、検証の順に進める。取得・閉鎖と実機確認はそれぞれ独立した責務として点検し、親統合へ結果を渡す。
