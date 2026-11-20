# タスク: nativeホストサーバー群の統合

## 実装方針

親T11の統合ownerを本workとする。T1で全体契約/原典と観測の索引を凍結し、T2–T11はそれぞれ独立full×autonomous workで詳細research/design/実装/検証/deliverする。T12で統合する。T1や共通clientのみで本work/親T11を完了にしない。

## 分割判定

design H0–H9は単独で検証・デリバリできる低結合の単位なので、subtaskではなく独立workを用いる。詳細未確認のserviceにresearch無しの設計継承を強いない。具体的slugは下のtaskに固定し、日付prefixと実際のIDはCLI作成時に決定してそのtaskへ追記する。既存3基盤workはreview/deliver済みで、本workのstate dependsOnに指定済み。独立workも必要な実装workのみをdependsOnへ指定し、本統合workの完了を前提にして循環させない。

## 作業順序と依存関係

依存は各taskの行を正典とする。実行は直列で、taskごとの検証/独立点検/strict/local commit成功とclean確認後に次へ進む。実機専用資産の条件が足りない操作は未確認のまま記録し、利用者の「難しければ他の作業を進めて」に従い着手可能な独立taskを先に進められる。条件不足を完了へ置換しない。

## リスク / 留意点

- 全独立workは新規native API。旧API/値表現/設定互換や移行codeを作らない
- 詳細wire/値/副作用は担当workのresearch/design承認前に実装しない。原典/実機はroot専管
- secrets/実データ/実wire/digest/vendor sourceは追跡しない。通常試験は合成fixtureでJava/ACS/Node/実機不要
- DDMは一般host frame/bootstrapを継承しない。spool/QGY/SQL workflowの共有ownerを複製しない
- 新しい必須判断が無ければcommit後も止まらず次へ。途中push無し。~~WindowsGUI保留は前workに残す~~（当時の状態。display-inputの6c911e4で解消し、H1 T7でもWindows launcher5を確認済み。過去の保留/失敗記録は同workに保持）

## テスト方針

T1は資料/JSON/数値件数/AC・依存/秘密混入/原典索引/未確認の整合を確認する文書taskで、製品コード不変のためCargoを再実行しない。各独立実装workは意味のある通常回帰・失敗注入/予算/秘匿・独立点検・Linux/Windows/compiled Node無し・必要なsafe liveを行う。T12は全feature組合せ/consumer/handle/取消/秘密/資源・handoffの横断統合、最後に本workの正式test/review/deliverを通す。

## タスク

- [x] T1: 全体境界・原典/観測索引と独立workへの機能割当てを凍結する
  対象: 本workのrequirements/research/design/architecture、service-anchors.md/internal-anchors.md、数値owner/receipt/primary-sources.json
  依存: なし
  AC: AC1, AC5, AC6
  完了: 上流独立点検、JSON/観測件数と秘密境界・未確認・coverageの確認、task差分点検を終えlocal commit。実装成功は主張しない

- [x] T2: 認証・共通pure codecをnativeで提供する（`native-hostserver-auth-core`）
  実作業: `20261116-native-hostserver-auth-core`。T1–T6は6eb0069〜cb875b0、formal test/review/local deliverを同workのstate/test-result/deliver記録で確認。package各50、workspace Linux474/Windows473、Node無し・空target package build、独立点検を完了。実接続/認証/TLSはT3へ引き渡す
  対象: 未特定（新規crate/auth/wireの詳細は独立full workで確定。起点はresearch F4–F13、service-anchorsの共通/認証）
  依存: T1
  AC: AC1, AC2, AC3, AC5, AC7
  完了: admission/秘密/対応level計算/sign-on codec/不正と費用、合成probeをLinux/Windowsで検証して独立work deliver。raw Source計算やfixture件数をnative成功へ配賦しない

- [x] T3: hostserverの実client/port/sign-on/TCP/TLS/closeを提供する（`native-hostserver-client`）
  実作業: `20261116-native-hostserver-client`。T1–T8を03244f5〜71e63afで段階commitしformal test/review/local deliver。package client99/pure55、workspace Linux480/524（default/client）・Windows479/523、同55成果物Node無し・fresh target client build・3経路2反復の単独signon＋全6認証/start/normal local closeを確認。根拠: 同workのtest-result.md/t7-live-verification.json、docs/reference/native-hostserver-client.md。H0の日付exact7仮定は3399fcf/F12/D35で原典/実機に基づき訂正。実機TLS/mac/date尾部意味、業務/新UIは未確認/後続
  対象: 未特定（client/transport。research F4/F7/F11/F13/F20、architecture I/O境界）
  依存: T2
  AC: AC2, AC3, AC4, AC5, AC6, AC7
  完了: I/O feature/期限/取消/相関/完了不明/検証付きTLSを通常試験・両OS・safe liveの可能範囲で検証しdeliver。TLS等未確認を明示

- [x] T4: command/program/service-program/メッセージ/PCMLを提供する（`native-hostserver-program`）
  実作業: `20261116-native-hostserver-program`。5つの子作業を個別に実装・正式レビューし、現行ソース `9b02c7e` で両OSの正式試験延べ7,606件、Node.js無しのhostserver再実行、読み取り専用実機各2回を確認した。型付きCLの業務成功、実機TLSと物理GUIの範囲は同workの `test-result.md` とD19に記録した。
  対象: 未特定（program module。research F17、service-anchorsのcommand/service-program/PCML）
  依存: T3
  AC: AC1, AC3, AC4, AC5, AC6, AC7
  完了: 引数/戻り/usage/CCSID/圧縮/DSL/PCML schemaとcall、失敗/副作用/cleanupを担当workで確定・実装・検証・deliver。PCMLを別socket serviceにしない

- [ ] T5: SQL/statement/marker/result/意味値/LOB/transactionを提供する（`native-hostserver-database`）
  実作業: `20261117-native-hostserver-database`。~~T4のWindows GUI条件待ち~~はT4の着地で更新した。SQL・LOB・取消の実機範囲と子06の正式回帰は記録済み。一時表の作成状態は未確認であり、親統合は継続中（D27・D28）。
  対象: 未特定（database module。research F14、service-anchorsのSQL/値）
  依存: T3
  AC: AC1, AC3, AC4, AC5, AC6, AC7
  完了: 精度/Null/CCSID/純DBCS/Unicode/date/time/LOB読書き、statement/locator寿命、commit/rollback/cancel/partialを確定・実装・検証・deliver

- [ ] T6: 取り込み/insert/batch/plan/cache/captureを提供する（`native-hostserver-sql-workflow`）
  対象: 未特定（database/workflow。service-anchorsの取り込み/plan、元db/plan-*は機能索引のみ）
  依存: T4, T5
  AC: AC1, AC3, AC4, AC5, AC6, AC7
  完了: SQL/program ownerの実consumerとして実装し、plan原典/権限・未知record/情報保持、行別部分結果/commit/cleanupを検証してdeliver。既存tableへ推測で書かない

- [x] T7: QGY object/user/job一覧を提供する（`native-hostserver-lists`）
  実作業: `20261119-native-hostserver-lists`。実装・検証のタスクコミットは `b9f506e`、`9c8430d`、`6e3e0c5`、`76e3308`。両OSの回帰・Node.js無しの延べ4,766件と、実機新規接続各2回の5ケースを確認。
  対象: `crates/hostserver/src/lists`、`client/command/lists.rs`、`docs/reference/native-hostserver-lists.md`
  依存: T4
  AC: AC1, AC3, AC4, AC5, AC6, AC7
  完了: typed entry/継続/handle/close、上限・中断時のcleanup結果を実装・検証・deliver

- [x] T8: spool/netprintの一覧・属性・本文・応答・削除とSCS consumerを提供する（`native-hostserver-spool`）
  実作業: `20261119-native-hostserver-spool`。T1〜T6は `fb3d3ad`、`77ea2dc`、`f9e1b6c`、`8fb681d`、`8f9d64e`、`2e68741`。両OSの正式試験延べ5,062件、起動確認12項目、Node.js無し実機各2回で自分のSCSとEOF・閉鎖・復号を確認。実機の正の応答待ち・返信・削除・TLS・物理印刷は未確認。
  対象: `crates/hostserver/src/spool`、`client/print.rs`、`client/command/lists.rs`、`docs/reference/native-hostserver-spool.md`
  依存: T4, T7
  AC: AC1, AC3, AC4, AC5, AC6, AC7
  完了: QGY/NP/本文/EOF/partial/CCSID/取得とdecodeの別予算を確定・実装・検証・deliver。SCS decodeだけを取得成功へしない

- [x] T9: IFSの一覧/stat/read/text/write/作成/削除/renameを提供する（`native-hostserver-ifs`）
  実作業: `20261119-native-hostserver-ifs`。T1〜T8は `dfeb77d`、`d48938b`、`a01f2b4`、`6a01f07`、`9ac0b95`、`86c9933`、`8595576`、`fc6a218`。正式試験延べ5,310件、smoke 12項目、Linux／WindowsネイティブのNode.js無し実機各2回で一覧・本文・内容CCSID・EOF・閉鎖を確認。実機での変更とTLSは未確認。変更は固定対向で確認した。
  対象: `crates/hostserver/src/ifs`、`client/ifs.rs`、`docs/reference/native-hostserver-ifs.md`
  依存: T3
  AC: AC1, AC3, AC4, AC5, AC6, AC7
  完了: offset/DSL/CCSID/部分I/O/closeと専用資産の変更試験境界を確定・実装・検証・deliver

- [x] T10: DTAQの属性/peek/消費/送信/待ち/create/delete/clearを提供する（`native-hostserver-data-queue`）
  実作業: `20261119-native-hostserver-data-queue`。T1〜T5は `5332f10`、`bce83ba`、`f1bfc77`、`1d004ee`、`4885238`。正式試験延べ5,420件、smoke 12項目。ACS高位・直接各2回とLinux／WindowsネイティブのNode.js無し各2回で、不在属性、同じ接続の非消費peekを確認した。正の属性・エントリー、消費、変更、TLSの新規実機は未確認。
  対象: `crates/hostserver/src/data_queue`、`client/data_queue.rs`、`docs/reference/native-hostserver-data-queue.md`
  依存: T3
  AC: AC1, AC3, AC4, AC5, AC6, AC7
  完了: key/entry/no-entry/timeout/取消/破壊的receiveの完了不明と再送禁止を確定・実装・検証・deliver

- [x] T11: DDMの専用接続/record layout/encoding/write/batch/closeを提供する（`native-hostserver-ddm`）
  実作業: `20261119-native-hostserver-ddm`。T1〜T6は `80b35d1`、`c7d09b7`、`ffcb104`、`1285149`、`a8ae023`、`0007480`。正式試験5,562件、smoke 12項目。Linux／WindowsネイティブのNode.js無し各2回で専用認証とローカル終了、ACS高位・直接各2回で認証と別接続での読み取り専用不在OPENを確認した。正のメンバー開閉・書込みとTLSの実機は未確認。
  対象: `crates/hostserver/src/ddm`、`client/ddm`、既存Program probeと公開手順
  依存: T2, T3
  AC: AC1, AC3, AC4, AC5, AC6, AC7
  完了: DSS/security/record/Null/部分完了/closeを確定・実装・検証・deliver。既存元機能のwrite/batchを落とさない

- [ ] T12: 全serviceと利用側の横断統合・両OS/Node無し・実機境界・handoffを検証する
  対象: Cargo.toml、各crateの公開入口、各独立workのdesign/test-result/review/receipt、docs/reference/native-hostserver-*、本work機能台帳
  依存: T2, T3, T4, T5, T6, T7, T8, T9, T10, T11
  AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7
  完了: 全機能→実装入口/primary/試験/liveの台帳、cross点検、全feature/consumerでの検証、秘密/handle/取消/費用とT7/T13引継ぎを確認しcommit。本work正式test/review/deliver後に親T11を更新する
