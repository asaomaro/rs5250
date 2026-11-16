# 仕様: nativeホストサーバー群の統合契約

## 概要

親T11の統合ownerとして、hostserverライブラリの責務・機能coverage・独立workの依存・共通の安全契約を定める。個別serviceは独立full workで詳細research→design→実装→検証→deliverし、本workで全体を統合検証する。共通認証/clientだけで全体を完了にしない。未確認のbyte配置・型変換を本設計から推測して実装しない（decisions D2）。

## 設計方針

Rustの`ts5250-hostserver`を新設し、pure処理とclient I/Oを分ける。base/EBCDIC/SCSのownerから狭く利用し、TN5250/3270/VT・アプリ・GUIへ依存しない。共通frame/認証→接続→各serviceの順で単独検証可能なworkを進める。Node/API/設定の互換adapter、既存ユーザーの自動移行は作らない。

低結合のserviceを設計継承だけのsubtaskへ押し込まず、各独立workに固有のresearch/designゲートを設ける。後続workがこの統合契約を具体化し、矛盾するprimary/実測が出たら本設計の判断を証拠付きで改める。詳細未確認を全体の承認で免除しない。

## 対象範囲

- `crates/hostserver/`、workspace/lock、service別の数値fixture・通常試験・compiled probe、`docs/reference/native-hostserver-*.md`
- 本workの機能台帳と独立workの進捗、各serviceの実機receipt、両OS/Node無しの統合検証
- T7へ設定・秘密の入力契約、T13へ操作分類/取消/意味値/診断のnative入口を引渡す。永続化、principal/owner/HTTP/MCP認可の実装は各ownerに残す

## 依拠する既存の事実

- Rust既存owner・codecの置換/非streaming性・base errorの非redact性は`internal-anchors.md` §§1–6。hostserver crateは存在しない。TNにあるreader/budgetを共通という名前だけで使わない
- ACS配布binary/同版sourceの版・hashは`primary-sources.json`、ライセンス/参照範囲はresearch F2/F3。原典表現は取り込まない
- 認証/共通要求の実測はresearch F4–F13と数値owner。異なるpassword levelの扱い、切捨て/例外、factor無視を、そのままnative admissionへ持ち込まない
- SQL/program/QGY/NP/IFS/DTAQ/DDMの責務はresearch F14–F19、`service-anchors.md`。DDMのDSS/交渉は20byte host frameと別
- 接続利用可否はF7/F20のsafe receipt。8service接続のみ2反復で、Rust/TLS/各業務操作の成功は未確認。所有付きの専用library/IFS資産は未指定（service-anchors末節）
- 詳細SQL型・全serviceのwire/取消/失敗分類・plan解析のACS classは未確認。各担当full workがその原典をrootで開き、観測/設計のゲートを通すまで該当製品コードを実装しない

## インターフェース / データ構造

### 所有と公開面

公開入口を`auth`、`client`、`program`、`database`、`lists`、`spool`、`ifs`、`data_queue`、`ddm`へ分ける。型は所有moduleから取得し、rootに全機能を再輸出しない。具体的な型/関数名・wire layoutは担当workの設計で凍結する。未実装moduleや常にUnsupportedを返す見せかけの公開APIを先に作らない。

- `auth`: credentials/substituteを非公開storageで保持。通常Debug/Display/serde/ログに本文を出さず、寿命を明示する。password-levelの計算はI/Oを呼ばない
- `wire`（内部）: host header/LL-CPのchecked codec。DDMは専用DSS codecを持つ。frameは機密性不明を既定とし、汎用Debugへ本文を出さない
- `client`: 接続先・明示portまたはmapper・`TransportSecurity`・timeouts/limits・credentialsを明示入力とする。グローバルenv/既存設定を探索しない。`TransportSecurity`は`Tls`/`Plaintext`の明示enum、builder既定は検証付きTLS
- 各service: typed operation/request/result、host diagnostics、handle/statement/locator/connectionの寿命を所有する。byte型/CCSID/Null/decimal scale/precisionとnative意味値を区別する。曖昧なString/float一種へ収束しない

### エラー・診断・操作完了

service固有の詳細を保つnative errorを定義し、一般error表示は固定分類・数値code・安全なstageだけにする。hostのmessage text、SQL文、パス、結果値、job識別子は一般Debugへ出さず、必要な利用側が明示的に診断を読む入口を別に持つ。既存baseの自由文errorへhost本文を無検討で包まない。秘密だけでなく業務データも一般ログへ流さない。

失敗には送信前に失敗した状態と、要求を送り完了が不明な状態を区別する情報を持たせる。複数item/record/rowの操作は確認済みの範囲と残りを分ける。network timeout/closeをrollback済み/未実行と断定しない。commit/queue消費/ファイル書込/コマンド・program実行を共通自動retryで再送しない。read-onlyの再実行も利用側の明示判断とし、clientは勝手に再接続して操作を再送しない。

### I/O・取消・資源

pure層は`std::net`/TLS/runtime/OSを呼ばない。clientのI/Oは`transport/`に隔離し、Tokioとrustlsを候補とする。DNS/TCP/TLS/frame/操作を含むdeadline、取消で接続を閉じる境界、TLS trust source/Windows providerを接続workのprimary API/実buildで確定する。特定runtimeの採用だけでtimeout保証を宣言しない。取消後に不完全frame/responseを残して同一接続を再利用しない。

各workはframe bytes、parameter count、累積受信/保持bytes、行/entry/継続回数、LOB/出力bytes、待ち時間の上限を単位・初期値・寿命・超過時の再利用可否まで定義する。packet上限で行/LOB/待ちの上限を代替しない。初期値はその担当designで有限値を固定し、巨大応答を受けてから制限しない。whole-job SCS limitはspool取得側のlimitとは別。

## 振る舞いの詳細

### 独立workへの機能割当て

| task候補 / work slug | 実装単位・利用結果 | 先行する実装単位 |
|---|---|---|
| H0 `native-hostserver-auth-core` | bounded header/LL-CP、認証admission/秘密owner、password-level計算、signon要求/返答pure codec、合成probe | base/EBCDIC |
| H1 `native-hostserver-client` | TCP/TLS、port選択、属性・資格認証、service開始/close、実client/probe、deadline/取消 | H0 |
| H2 `native-hostserver-program` | command、program/service-program、メッセージ、引数・戻り、PCMLの解析/取得/値変換とcall | H1 |
| H3 `native-hostserver-database` | connection/statement/markers/rows、decimal/date/time/CCSID/Null、LOB read/write、transactions/cancel/close | H1 |
| H4 `native-hostserver-sql-workflow` | 取り込み/insert/batchと部分結果、plan/cache/captureの取得/解析 | H3。具体的program呼出しを用いる機能はH2も先行 |
| H5 `native-hostserver-lists` | QGY object/user/job、継続/entries/handle close | H2 |
| H6 `native-hostserver-spool` | spool一覧/属性/本文/メッセージ応答/削除、netprint、SCS decoder/HTMLへの実consumer | H2/H5/SCS |
| H7 `native-hostserver-ifs` | 一覧/stat/read/text/write/作成/削除/rename、offset/CCSID/partial/close | H1 |
| H8 `native-hostserver-data-queue` | 属性/read/peek/write/待ち、create/delete/clearと副作用分類 | H1 |
| H9 `native-hostserver-ddm` | 専用security/DSS、record layout/encoding/open/write/batch/closeと部分結果。元機能のwriteを必須とし、read/position/lock追加は原典調査で必要性を決める | H0/H1の秘密・I/O機構だけ。一般frame/bootstrapを使わない |

H0の暗号/admissionやH3の値/LOB等を「各work任せ」という理由で空実装にしない。担当workの完了条件として実consumer/通常試験/両OS/安全な実機確認範囲と未確認を要求する。H4のplanで権限不足等が出た場合は正確に分類し、架空のplanを返さない。schema/未知recordの情報を保持する型はそのresearchで確定する。

### 統合フロー

本workのtasksで各独立workを順序付け、rootが1つずつfull workflowを完了させる。各taskのローカルcommitを確認して次へ進む。別workへ移る前に本workの資料と決定を含むreview可能なcommitを作る。全H0–H9と横断統合が終わるまで本work/親T11は未完了。

```mermaid
flowchart LR
  A[共通pure認証/frame] --> B[client TCP/TLS/sign-on]
  B --> C[program/PCML]
  B --> D[SQL/LOB]
  D --> E[取り込み/plan]
  C --> F[QGY一覧]
  F --> G[spool/netprint/SCS]
  B --> H[IFS]
  B --> I[DTAQ]
  A --> J[専用DDM codec/security]
  B --> J
  C --> G
```

図のB→JはI/O機構だけで、一般host frameの依存を意味しない。H4がprogram経由の機能を持つ場合、tasksの依存へH2を加える。

## ドメイン固有の考慮

ACSの実binary・実機を優先する。source commentsのAES誤記/古い判断や、元TS export名を事実の代わりにしない。切捨て/情報損失・例外をnativeへそのまま移さず、原典観測と採否を各decisionsへ残す。国別ユーザー文字/Unicode password/UTF16長/不正unit・level0/1/2/3/4・追加要素/未知levelのadmissionをH0/H1で具体化する。認証失敗で方式や平文へ黙って降格しない。

host認証とアプリ認証は別である。ライブラリは明示credentialsを利用し、T7が安全な永続化、T13がprincipal/owner/trusted config・API露出を担う。host login成功はアプリ利用許可ではない。

`.env`は読まずprocessへ渡す。実機前に`.env.verify`を読み、実データ/接続先/資格情報/通信/digestを追跡しない。原典source/class/専有blobもscratchのみ。通常試験は合成numeric fixtureで、Java/ACS/Node/ネットワークに依存させない。

変更の実機試験は所有・用途・cleanupを確認した専用資産だけで行う。queue通常readも消費操作である。条件不足なら該当機能のliveを未確認とし、通常実装/試験を消さず、他の独立taskを進める。全体としてユーザー判断無しに進められなくなった時点で不足事項をまとめて確認する。

## エラー処理 / 異常系

短いheader/LL<6/長さ超過/offset overflow/不整合template/相関違い/未知service reply/不完全chainは、有界なnative errorへする。panic/無制限確保/host本文を含む一般errorは不可。後続bytesを別replyとして読み直す等の推測recoveryはしない。service固有未知recordは、情報保持できると確認した形式だけraw意味値として明示保持し、未知形式を成功扱いしない。

`read`/EOF/empty/no-entry/partial/host errorをserviceの実意味で分ける。close失敗を完了へ上書きせず、主操作の結果とcleanup結果を両立して返す。native trait/Dropはローカル消去・接続closeに使えるが、host側rollback/handle解放成功まで保証したと記録しない。

## 受け入れ基準との対応

- AC1: 入力は親T11、requirementsの機能一覧、service-anchors。H0–H9の台帳を実装入口/原典/通常試験/live境界へ対応付け、互換入口を作らない
- AC2: 入力はF4–F13/F20の原典・数値・接続receipt、H0/H1で補う詳細researchと実測。純粋な認証/codecとI/O/TLS/closeを通常試験/両OS/実機で検証する
- AC3: 入力はH2–H9の原典/合成観測・通常client/probe。各serviceのbytes/型/CCSID/精度/Null/LOB/部分結果を詳細designで固定し実装・検証する。H0/H1だけでは満たさない
- AC4: 入力は各operationの送信/返答/失敗注入・原典と専用資産live。部分結果・完了不明・cleanup・明示retryの型と試験で誤った自動再送を防ぐ
- AC5: 入力は各workで固定した有限budget/不正・分割/中断fixturesとsecret sentinel。確保前の上限、累積資源、一般error/Debug/ログ非露出、panic無しを通常試験と変異で確認する
- AC6: 入力はrootが`.env.verify`確認後に実施する複数の安全な実機観測。接続/業務read/変更を分けたreceiptを持ち、専用資産が無い変更とTLS等は未確認として条件を渡す
- AC7: 入力は各独立workのLinux/Windows成果物と通常試験・compiled Node無し、最後の全体統合。T7/T13へnative契約を渡し、GUI/OS IME/mac実機の成功へ読み替えない

## 複雑度の自己評価

新crate・認証/transport/複数service・型/秘密/資源/取消が横断するためarchitectureを実施する。これは単一のbyte実装仕様ではなく、独立work群を終えて全体を統合するための仕様である。各workの詳細research/designを飛ばせる承認にはしない。
