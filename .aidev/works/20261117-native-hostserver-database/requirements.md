# 要件: native SQL / statement / result / LOB / transaction

## 背景 / 課題

Rust/TauriでNode.jsに依存しない新規製品を提供するため、外側`20261116-native-hostserver/tasks.md`のT5を扱う。利用者は旧Node API/設定/JS値との互換・初回移行処理を不要とし、Windows対応・確認が必要な事案までのaidev自律継続・taskごとのlocal commitを指定している。charterは無い。

前提のnative-hostserver-clientは339ba7eで正式test/review/local deliver済み。現物の`src/handshake/mod.rs`はService::Database、`src/client/mod.rs`はClient、`src/client/connection.rs`は認証済みConnectionとmetadata/closeを提供する。一方、`src/lib.rs`と`src/client/mod.rs`にdatabase/SQL/statement/LOB moduleは無く、認証/startの成功をSQL実行可能とみなせない。詳細調査の起点は外側research F14とservice-anchors.md「SQL本体」「SQL値」であり、完成したSQL wire/意味値契約ではない。

native-hostserver-programのWindows GUIは環境待ちのまま保留されている（同work D16/D17、bf57a73）。当T5の依存はT3で、T4依存のworkflow/list/spoolを先行完了する意味ではない。

## 目的 / ゴール

利用側が明示したSQLとnative入力を認証済みdatabase会話で実行し、行/列/更新件数・警告/診断・NULL/精度/文字表現を取り違えず扱える状態にする。statement/result/LOB/transactionの寿命と失敗後の会話・完了不明が明確で、後続workflowが認証/値/資源管理を複製せず利用できる状態を目指す。

## ユーザーストーリー

- US1: 業務機能の開発者として、SQLとmarkerを明示しstatementを準備/実行して行・列情報・更新件数を取得したい。なぜなら各consumerで要求/返信やhost診断の解釈を重複させず、結果無しと失敗を取り違えずに使いたいから。（AC1, AC2, AC6）
- US2: データを扱う開発者として、NULL、文字/バイナリー、精度を保った数値、日時、LOBを情報を落とさず読み書きしたい。なぜなら丸めや文字置換で業務データが黙って変わることを防ぎたいから。（AC3, AC4, AC6）
- US3: 運用/組込側として、transactionとstatement/result/locatorを所有し、期限・取消・切断・部分結果に応じた状態を知りたい。なぜなら副作用のある要求を失敗後に誤って再実行せず、確認できたcleanupと完了不明を区別したいから。（AC4, AC5, AC6）
- US4: 後続workflowの開発者として、両OSで確認できるnative入口と制約を辿りたい。なぜなら旧TS形式や接続/型/予算を複製せずに高位機能を構成したいから。（AC1, AC7）

## スコープ

### 対象

- SQL database serviceの認証後の設定/対応能力、statement prepare/marker/execute、resultのmetadata/fetch/終端と更新件数、診断/警告・複数結果や部分結果の対応境界
- native SQL意味値: NULL、文字/バイナリー、整数/decimal/浮動小数点、EBCDIC/SBCS/純DBCS/Unicode、date/time/timestamp等。対応範囲と変換失敗を原典で確定する
- LOBの読書き/locator/分割取得、長さ・文字数/byte数・終端・statement/会話との寿命、部分I/Oと取消
- auto-commit/明示transaction・isolation等の必要設定、commit/rollback/closeと副作用の完了不明
- 共通Client/Connectionへの結線、入力/返信/metadata/保持容量/総作業量の予算、期限・取消・相関・所有と秘密の境界
- native公開手順と後続T6 SQL workflowへの入口、Linux/Windowsの通常回帰・compiled Node無し・確認可能な安全実機の複数経路/反復

### 対象外

- 旧Node/TS API・設定・JS値表現・coercionの互換、初回移行、自動コンバート
- upload/insert orchestration、plan/cache/capture、QGY list、spool、IFS/DTAQ/DDM、一般workflowそのもの。これらは外側T6以降の責務
- HTTP/MCP/永続設定/認証所有ストア/新UIへのSQL公開。低位API追加を上位の認可や信頼設定の代替にしない
- 推測した既存table/schema/libraryへの変更、実データ/秘密/実wire/識別子/digest/vendor表現の追跡、元repo変更、途中push、macOS実機

## 機能要件

- Database認証/startからstatement/実行へ進む実consumerを提供する。一般frame、sign-on、RDBの設定/SQL操作を混同せず、対応能力/型/機能を交渉又は事前検査してから送る
- SQL本文とmarkerは明示入力とし、順序/個数/型/precision/scale/長さを検査する。暗黙の文字列数値化、NULLの空値補完、lossy変換、切捨て/丸め、未対応型の別方式fallbackを行わない
- prepare/execute/fetchの成功、行/結果無し、更新件数、警告、SQL診断と通信失敗を別に扱う。複数の返信/結果や未対応metadataがあるとき情報を黙って捨てず、対応しない部分は明示する
- 文字数/UTF16 unit/host byte数、固定/可変領域、scale/符号・日時の精度を区別する。未知型/CCSID/値や不正長を明示し、読み取れたraw/診断の保持と公開条件を設計で確定する
- LOBはcallerが有界に利用でき、長さを検査する前の全量確保や、途中終了を成功した完全値へ補完しない。locatorとresult/statement/会話の所有と失効条件を明示する
- transactionの設定/境界・commit/rollback/closeの結果を区別し、切断/timeout/取消で副作用が完了したか不明なら不明のまま保持する。自動再接続/再実行で正常化しない。取消の実経路と限界は原典で確認する
- 資源は正しいowner/会話で取得/利用/終了する。cleanupの失敗や未確認を主処理成功で隠さず、取消/破棄で残るremote状態を明示する

## 非機能要件 / 制約

Rust 1.100.0、新規native API。pureな値/codecはI/O/runtime/TLSを強制せず、接続APIは既存任意client featureの所有基盤を使う。共通認証/CCSID/値/予算の正しいownerを調査し、複製や旧公開名を守るためのalias/reexportを作らない。具体的なmodule/dependencyと対応型はresearch/designで定める。

外部入力・metadata/rows/LOB・受信/保持/作業量を有界にする。SQL/値/診断/資格情報は所有・消去・明示borrowを基本に、Debug/ログ/一般errorへ露出しない。全copy消去・OOM回復・同期OS処理の即時取消など、保証しない限界も明記する。stdio MCPのstdoutを診断に使わない。

rootがactual ACS頒布物を直読し、定数/byte配置/手順という事実だけを自分の表現で実装する。既存TSは機能索引であり正典/移植表現ではない。原典で確認した版・license・対応/非対応と、未確認を分ける。通常回帰は合成入力/owned loopbackだけでJava/ACS/Node/実機を要さない。

実機は.env.verifyを起点とし、秘密envは読まず明示process入力で渡す。VALUES等の安全な読み取りや、所有・寿命が実測で確定した接続専有資産だけを使う。専用libraryを推測せず、必要な利用者判断が出たときだけ確認する。Windows必須、macは実機が無い。taskごとの適切な両OS検証/独立点検/strict/local commit/clean後に次へ進み、最後だけまとめてpushする。

## 完了条件（受け入れ基準）

- [ ] AC1: SQLの操作/対応能力・wire/metadata/値/資源の機能割当てと対応/未対応境界が原典/観測に辿れ、新規native APIと後続T6の責務が明確で旧互換/移行入口が無い
- [ ] AC2: 認証済みDatabase会話の設定、statement prepare/marker/execute/result metadata/fetch/終端・更新件数と診断/警告・複数/部分結果の対応範囲を扱い、通常試験と確認可能な安全実機で実consumerとして検証できる
- [ ] AC3: native値のNULL/長さ/精度/scale/符号・SBCS/DBCS/Unicode/日時を情報を落とさず扱い、不正値/未対応型/変換不能を明示し、原典数値と正常/境界/異常回帰で確認できる
- [ ] AC4: LOBの有界な読み書き/locator/分割/長さ/終端とstatement/result/会話の寿命を扱い、途中失敗/取消/失効/closeを通常回帰と確認可能な安全実機で検証できる
- [ ] AC5: auto-commit/transaction設定・commit/rollback/closeと期限/取消/切断で、未送信と送信後の完了不明、主処理とcleanupの結果を区別し、誤った再接続/再実行や資源再利用を反証試験で防げる
- [ ] AC6: 外部入力・受信/metadata/値/rows/LOBの保持容量と総作業量を予算内に保ち、秘密/実識別子の非露出・所有/消去と保証限界、pure/I/Oの依存境界を型/通常試験/意味ある変異で確認できる
- [ ] AC7: Linux/Windowsのbuild/test/必要examples/compiled Node無し・起動回帰、Source/nativeの安全実機の別経路/複数fresh結果と未確認を記録し、外側T5と後続workflowが具体的なAPI/手順/資源責務を辿れる

## 未確定事項 / 確認したいこと

Database操作の要求/返信/SQLDAとformat、設定/能力/statement・result・locator handle、SQL診断/SQLSTATE/更新件数、各型の幅・精度・CCSID/日時、LOB/継続/fetch・複数結果、auto-commit/isolation/commit/rollback・取消の経路/完了不明、共通Connection ownerの拡張点、default/任意featureの構造、依存license、静的予算/動的保持、実機の安全query/接続専有資産の作り方と寿命はresearchで確定する。H1の認証成功やT4のprogram検査をSQL業務成功へ補完しない。現時点で新たな利用者判断が必須なSQL事項は無い。

## 調査不足の自己評価

複数のbinary format・意味値とlocator/transactionの副作用/取消が跨がり、詳細は未確認である。full×autonomousのrequirements独立点検後、researchを挟み、必要なarchitectureとtask分割を判断してから実装する。既存索引を承認済みの詳細仕様として扱わない。
