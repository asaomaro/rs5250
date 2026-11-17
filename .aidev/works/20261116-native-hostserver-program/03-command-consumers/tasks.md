# タスク: command定義と非program message queueのconsumer

## 実装方針

親tasks T3の凍結scopeを8つの直列taskへ具体化する。親requirements/design/architecture/researchを継承し、再分割しない。pure XML→定義→CL→取得plan→接続consumer、pure queue→接続consumerの順で既存program plan/replyと単一OperationGuardへ結ぶ。旧TSの型/公開API/互換・移行入口は作らない。PCMLと新probe、親の実機/GUI統合は兄弟へ残す。

## 作業順序と依存関係

下の依存に従う。既存実装と同じownerを使うため、共通XMLとpure planを固めてから接続へ結ぶ。各taskの検証・独立点検・strict・local commit・clean確認後に次へ進む。

## リスク / 留意点

- 原典/実機/OS/Cargo/fmt/変異/工程/台帳/commitはrootが所有し、内部Rust author/内部点検だけ委譲する。author編集中のCargo/fmtと、複数Cargo/OS/変異の同時実行をしない
- XMLの原文と属性値/入力値/CLは消去ownerで保持し、明示borrow以外に本文を出さない。quick-xml内部tag copy/allocator/OS/callerのコピーまで消去できると主張しない。全数/深さ/領域/展開の予算は確保前に検査する
- raw ownerとtyped結果を分け、取得後の意味検査失敗をInputへ誤分類しない（D2）。valid terminal後のtyped拒否とwire破損/予算失敗/期限超過を分ける。guardは内部のsize/fullとdecode/buildを含み、自動再送/再取得無し
- D3のschema名を合成fixtureの起点にし、未知の型/構造/検証条件を保持してbuild Unsupportedにする。実機XML/vendor表現/実識別子はfixtureへ入れない
- cacheは接続内だけ最大16件/合計XML1MiB。既定Refresh、明示ReuseSnapshotとcached表示。全business要求送信直前に共通経路でinvalidateし、取得二回の最後に正常定義だけ格納する。pure parse/buildや未送信の拒否では消さない
- QCDRCMDD errorはInput4zero、QMHRCVM errorはInput4zero/Output8。service errorの初期化と混同しない。queue処置は副作用を持ち、取消/期限切れはremote完了不明を維持する

## テスト方針

各taskでLinux/Windowsのpure/client all-targetsと必要example事前build、pure依存境界、fmt/clippy、compiled Node無しを差分に応じ検証する。数値配置は独立literal oracle、通常fixtureは独自合成値だけを使う。意味あるmutationはrootが一つずつ行い、検出と復元後成功を記録する。子の最終test/reviewはtaskcheckと別に実施し、機能を跨ぐ不変条件をcross点検する。親のdefault/client workspace全体・両OS起動・Source/Linux native/Windows native安全live2反復はここで完了扱いにしない。

## タスク

- [x] T1: bounded共通XML readerを実装する。UTF8/単一root/終端/禁止control/属性重複/不一致/DTD・外部entity・未知entity・非UTF8宣言を検査し、既知/numeric参照はcount後に消去領域へemitする。node/depth/attribute/展開byte上限とraw range所有、secret非露出を反証する
      対象: 新規`crates/hostserver/src/program/xml.rs`、`program/{mod,error,limits}.rs`、`crates/hostserver/Cargo.toml`/`Cargo.lock`、新規XML tests。quick-xml0.42.0/default-features=[]の既存lockを使用 — research P1、architecture C6/C8/XML所有、子D1/D3
      依存: なし
      AC: AC1, AC3, AC6
- [x] T2: CDML CommandDefinitionのraw/tree/既知metadataを実装する。QcdCLCmd/Cmd/Parm/Qual/ElemとSpcVal/SngVal/Values/Valueを処理し、名前/数値/必須属性/keyword重複/構造を検査する。未知metadata/検証条件を保持し、parse可能とbuild対応可能を分ける
      対象: 新規`crates/hostserver/src/program/definition.rs`とtests、`program::xml`、既存`program::names`の借用validator抽出（子D9のanchor補足） — research F11/L7、architecture C6、子verification/source-definition-schema.json・D3
      依存: T1
      AC: AC1, AC3, AC6
- [x] T3: 消去所有ClValueと型付きCL builderを実装する。Text/Name/Special/Integer/Decimal/Qualified/List/Elements、引用apostrophe二重化、完全修飾target/定義keyword順序、必須/重複/繰返し/既知制約/長さ/CASE/小数を検査する。未知の検証条件/型はUnsupported、raw syntax/allowUnknown無し、既定省略はhostへ任せる
      対象: 新規`crates/hostserver/src/program/cl.rs`とtests、`program::definition`/`values`/`limits::CommandUnits`、`program::xml::Nodes`前後走査の無確保共有（子D17のanchor補足） — research F21、design command definition構築、architecture C6、子D2/D3
      依存: T2
      AC: AC1, AC2, AC3, AC6
- [x] T4: pure QCDRCMDDの二段階planと返却領域解釈を実装する。6引数/DEST0100/CMDD0100/固定37/qualified target/job CCSID、receiver8→checked available+8、offset8からreturned UTF8、長さ/終了/変化を検査する。両raw replyとtyped失敗を保持し、ChangedDefinition時に第三要求を作らない
      対象: `crates/hostserver/src/program/definition.rs`または同owner下のretrieval module、`program::wire::{prepare_program,CallReply,Output}`（stored prefix借用helperは子D19のanchor補足）、新規tests — research F11/L7、architecture C6/C9、子D1/D2
      依存: T2
      AC: AC1, AC2, AC3, AC6
- [x] T5: clientのretrieve_definition/型付き構築実行と接続内snapshotを結線する。同じguard/絶対期限でsize/full/parse/build/任意CL送信を行い、raw/cached/typed failure/dispositionを分ける。共通send直前cache invalidate、上限/connection・target・CCSID・VRM・DS分離、Refresh既定とReuseSnapshot明示、取消/受信済み後の失敗/host拒否を検証する
      対象: `crates/hostserver/src/client/command.rs::{ReadyCommand,OperationGuard::execute,CommandClient}`と同ownerの補助module、`program::xml::Document`の借用copy/共通kernel（子D22のanchor補足）、`program::{definition,cl}`の実測Current selector保持/構築拒否（子D23）と`client::error::Phase`/既存probeの閉じたphase名同期、新規definition client tests、既存`tests/client_command.rs`とXML回帰 — architecture C9/定義再利用、design command definition、子D2
      依存: T3, T4
      AC: AC1, AC2, AC3, AC5, AC6
- [x] T6: pure QMHRCVMの入力planとRCVM0200結果を実装する。9必須/任意CCSID10、固定37、job CCSID target、key/selector/wait/action/receiver176..8MiBとD4の制約、error8、empty8/0、固定176/各returned・available/非整列status/CCSID/partialを検査する。全rawを保持し、Remove keyを無効型、Same/Oldは返却keyそのまま、本文の欠落補完や再取得無し
      対象: 新規`crates/hostserver/src/program/message_queue.rs`とtests、既存`program::{wire,names,limits}`（Outputのrange copy核共有は子D27のanchor補足） — research F15/F16/L4/L5、architecture C7、子D1/D4
      依存: T4
      AC: AC1, AC2, AC3, AC6
- [x] T7: client queue受信を同じprogram guard/期限/typed結果へ結線する。local Forever期限維持、全actionの再送無し、empty/partial/API拒否/typed失敗/raw、取消/分割frame/host拒否/最終deadline/closed、cache invalidateとcounterを通常peerで検証する
      対象: `crates/hostserver/src/client/command.rs::CommandClient/OperationGuard`と同owner private child/typed完了核、client明示export/Phase::Queueと既存probeの閉じたphase名、新規queue client tests（子D31のanchor補足） — architecture C7/C9、design 非program message queue、子T6/D4
      依存: T5, T6
      AC: AC1, AC2, AC3, AC5, AC6
- [x] T8: XML/定義/CL/queueと既存command/program/serviceを跨ぐ境界・予算・secret/取消・cache不変条件を補強し、公開referenceの現行API/対応範囲/保証限界/兄弟入口を同期する。source安定後にcross点検し、各検証がpure/peer/実機のどれかを区別する
      対象: `crates/hostserver/tests/`/該当private tests、`client/command/definition.rs`のcached target早期解放（子D34）、`docs/reference/{native-hostserver-client,native-program-values}.md`、本子verification/review記録 — architecture C6/C7/C9/検証方針、parent tasks T3、子D1..D4
      依存: T7
      AC: AC1, AC2, AC3, AC5, AC6

- [x] T9: 正式review R1のshould1を修正する。Decimalの元Vec保持capacityを同じsecret ownerから参照し、ClValue受入れ時にString/groupと同じTotalBytesへ課金する。大容量/少桁の所有移譲を境界回帰で反証し、public API/値の意味/複写・縮小を変えない
      対象: `crates/hostserver/src/secret.rs::SecretBytes`のcrate-private容量参照、`program/values.rs::Decimal`のcrate-private保持量参照、`program/cl.rs::ClValue::decimal`、`crates/hostserver/tests/program_cl.rs`、本子verification/review — 正式review R1 should1、D37
      依存: T8
      AC: AC1, AC3, AC6
