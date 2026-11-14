# 構造設計: baseの共有ログとpure設定

## アーキテクチャ概要
pure設定は独立moduleとし、loggerの共有cell/handle/borrowed messageをbaseのlog moduleに集約する。I/Oを選ぶアプリloggerとライブラリのno-op既定を分離する。runtime依存を追加しない。

```mermaid
flowchart LR
  App[アプリ自身のstderr・監査sink] -->|set_log_sink| Factory[baseの単一factory cell]
  Callers[SCS・端末・hostserverのchild handle] -->|各callでArcをsnapshot| Factory
  Callers --> Bindings[live bindings handle]
  Factory -->|guard解放後にfactoryを呼ぶ| Backend[注入CoreLogger]
  Backend --> App
  Oracle[隔離した原版pure oracle] --> Saved[保存済みtagged契約]
  Saved --> Tests[Rust-only契約試験]
```

## コンポーネント / モジュール
- `crates/base/src/log.rs`: private factory RwLock、LogBindings/BindingValue、ChildLogger/LOG、LogMessage、CoreLogger/LoggerFactory。所有とlockの方針をここだけに置く
- `device_env.rs`: 8属性/変種の値型。codecやloggerへ依存せずlegacy aliasのKBD差を保持
- `tcp_keepalive.rs`: float入力の既定/厳密検証とvalidated getter。socket I/Oへ依存しない
- `evidence_fonts.rs`: 7候補とindex。実フォント環境の検出を持たない
- 既存 `errors.rs`: static socket hint表とstr/UTF16入口を追加。ErrorCode/As400Errorは既存の実体を維持
- 既存 `lib.rs`: moduleを明示的に公開。他protocolやserverからloggerの実体を再定義しない
- `reference/base-support-oracle/generate.mjs`: 原版pure観測だけ。JSONはtagged number/UTF16 units、原版外の新規先へ保存。src/distの出所を記録
- `contracts/base-support/fixtures.json`: 原版事実とRust再生範囲/JS宣言外を区別する。既存contracts/baseを変更しない
- `crates/base/tests/support_contracts.rs`: pureな追加契約。`tests/log_contracts.rs`: logger操作列、任意型/live/reentry/thread/panic。旧 `tests/contracts.rs` は既存7を維持

## インターフェース / データモデル
仕様のAPIはdesignの各節を正典とする。構造上の不変条件は以下。

| 所有者 | 保持するもの | 解放・利用 |
|---|---|---|
| baseのfactory cell | Option<Arc<LoggerFactory>> | setter/resetで置換。取り出した旧Arcはguard解放後にdrop |
| ChildLogger / LOG | live LogBindingsだけ | factory/loggerを保持しない。cloneはbindings共有 |
| LogBindings | Arc<RwLock<map>> | getter/snapshotはArc値をcloneしてguardを解放、insert/removeは旧値を外へ持ち出す |
| 1回のlevel/query | factory Arc、返されたlogger Arc、borrowed LogMessage | callback前に内部guardを解放。完了後にcall所有分を解放 |
| 呼出側 | messageのstrまたはu16 slice | callが終わるまで借用を保つ。sinkが保存する場合は所有値へ変換 |
| アプリ | sinkのI/O先・flush・監査寿命 | baseへ監査の所有を渡さない。base resetでアプリ自身のログを止めない |

Mapのキー変換と新しいArcの生成はguard取得前に済ませる。ユーザー型の比較/整形/Dropをguard内で実行しない。snapshotはmapと値handleの一貫した組であり、opaque値内部の深い状態まで凍結するものではない。

## 処理フロー / シーケンス
```mermaid
sequenceDiagram
  participant C as ChildLogger
  participant F as base factory cell
  participant S as 注入factory/logger
  C->>F: read guard・Arc clone
  F-->>C: factory snapshot・guard解放
  C->>S: factory(bindings)
  Note over S: set/resetや別logへ再入してよい
  S-->>C: logger Arc
  C->>S: 該当level(LogMessage) またはenable query
  Note over C,S: 内部guardを保持しない
```

1. handle生成はbindingsを保持するだけでfactoryを呼ばない
2. 各callはfactoryを一度だけsnapshotする。Noneなら無出力またはfalse。Someならfactory1回と当該method1回を呼ぶ
3. factoryが途中でset/resetしても、そのcallは取得したfactory/loggerで完了し、次のcallは新しいcellを読む。debug methodで追加のqueryをしない
4. setter/resetはwrite guard内でOptionを置換し、guard解放後に旧factoryをdropする。dropからの再入も同じ規則を使う
5. bindingsのinsert/removeも旧BindingValueのdropをguard外へ出す。mapを読んでいる間にuser callbackを呼ばない
6. callback panicは伝播し、内部lockを保持していないためpoisonしない。private lockがpoisonしている場合は中身を回復し、黙ってログを捨てる分岐を作らない
7. thread間の観測点はfactory snapshot。切替前に開始したcallの完了順序や、opaque値内部のtransactionは保証しない

LogMessageはText/Utf16を同じ意味のunit列として扱い、lossy化しない。strの便宜methodとutf16 methodは同じtrait経路へ入る。hintも同じstatic表を使ってstr/raw-unit両方の意味を揃える。

## 設計判断
- Arc/RwLockの短い保護区間を採用。mutexをcallbackまで保持する案は再入deadlockになる。handle生成時のfactory固定は原版の切替契約を失う
- bindingsをAnyの共有mapにする。String限定は公開値を狭め、serde_json normal依存はpure baseの依存を増やす。opaque値の型/内部同期は呼出側が保持する
- 借用LogMessageによりnative strの不要なunit変換を避け、raw UTF16も保持する。暗黙の置換で&strへ丸めない
- 参照fixtureはJSのsingle-threadな事実、reentry/Drop/thread/panicの安全はRust独自試験で示す。JS事実からthread保証を捏造しない
- deadlock probeは同じcompiled testのchild modeで起動し、親が有限deadlineで終了確認・失敗時kill/waitする。probe専用の偽passed/ignored項目を作らない

## tasksへの申し送り
1. 出所付きfixture採取を先に固定し、pure設定/診断を別task、共有loggerを独立taskにする。全てserialで各commit成功後に次へ進む
2. loggerの操作列は原版と再生比較、任意型/Arc共有とmutable bindings、全level raw unitsを確認する。再入はfactory・method・旧factory Drop・旧binding value Dropを含める
3. thread試験は同期を明示し、待機を有限にする。callback panic後に再設定/別callできることを検証する
4. lifetimeの反例（factory固定、guard内Drop、bindingsのdeep copy、raw unit置換等）を変異で検出し、復旧してからcommitする
5. 両OS最終検証と既存smokeを終えて親のbase sliceを更新する。SCS/実端末/アプリaudit/FFI・TS提供形態を未完了へ残す
