# タスク: native Database consumerの統合

## 実装方針 / split判定

新native SQLの値・予算・metadata・会話・資源・取消が共同で成立する大規模変更を6 subtaskへ分ける（D24）。producerの通常検証/レビュー後にconsumerへ進み、部分のpure合格をSQL実機成功や単独deliverへしない。単純なnumeric移動だけを子にせず01内の先頭コミットにし、新SQL値契約と組み合わせる。子のscopeは下記で凍結し、詳細tasksは各子工程で分解する。design/architectureを複製しない。

## 作業順序と依存関係

下の`依存:`を正典とする。各子reviewが正式承認されたときだけrootが対応チェックを更新する。子はtasks/coding/test/review、親は統合test/review/deliverを所有する。子同士の共有APIが変わればproducer/consumerと対資産を同期し、必要な子のcoding/test/reviewへ戻す。programのWindows GUI待ちは別workに残し、通常desktopが利用できればcheckpoint後に追加確認無しで再開する。

## リスク / 留意点

rootは原典/実機/OS/Cargo/fmt/意味変異/秘密scan/state/tasks/commitを所有する。authorと通常内部点検だけ委譲できる。author編集中にCargo/fmt/mutationを走らせず、各実装taskの検証/独立taskcheck/strict/明示stage/秘密scan/ローカルコミット/clean成功後に次へ進む。途中push/PR無し。旧互換/設定変換/初回移行は作らない。

Set/Connection、output marker LOC、package/array/VLF/old圧縮、mixed CLOB任意位置writeの未対応と、logged表rollback/純SQL中断等の未確認を隠さない。Sourceの情報欠落や負cleanup RCを正常へ平坦化しない。子末尾のcrossと正式test/reviewをtaskcheckで代用しない。

## テスト方針

各子はLinux/Windowsの対象package default/client試験、必要examplesとcompiled Node無し（追加時）、値・予算・framing/資源/取消の意味ある反証/変異を行う。通常回帰は合成入力/owned loopbackだけでJava/ACS/Node/実機不要。新公開入口のtype/visibility/暗黙表示、旧再輸出無し、依存方向も検査する。

親は同一最終snapshotのworkspace default/client両行列、必要examples、clippy/fmt、compiled Node無し、Linux専用Xvfb/Windows native launcher/GUI、Source/Linux native/Windows nativeの安全2freshを統合検証する。Source/liveのraw/値/識別子はRAMだけ。安全定数/LOB入力・出力/専有QTEMPだけで、通信不明後の反復/別会話cleanupはしない。mac/TLS/IME等は実施できた範囲と未確認を明示する。native mode2が拒否された場合はcodingへ戻し、自動fallbackしない。

## タスク（子scopeの正典）

- [x] T1: 01-scalar-contracts — 共有numeric核を正しいownerへ移し、SQLのlimits/retention/work/errorとnative scalar値・NULL/mapping/unsupportedの新規契約を実装・通常検証・reviewする。remote I/O/LOCを先に作らない
      対象: 新規`crates/hostserver/src/numeric.rs`、`database/{mod,error,limits,value}.rs`、既存`program/{values,cl,pcml/value}.rs`と全Decimal利用側 — research A4/A5/F14/F16/F22/F23/F29/F34、architecture C1/C2/C4
      依存: なし
      AC: AC1, AC3, AC6
- [x] T2: 02-wire-formats — SQL request/attrs/reply/SQLCA/diagnostic、plain/RLE、original/extended/super metadataとscalar rowの純粋codecを実装・通常検証・reviewする。未知/variable/package/streamを通常scalarへ入れない
      対象: 新規`database/{wire,attributes,format,row,diagnostic,rle,lob}.rs`、既存`wire::{Header,FrameView}` — research A6/A8/F2〜F4/F8〜F10/F18/F19/F28/F32/F35/F37、architecture C3/C4
      依存: T1
      AC: AC1, AC2, AC3, AC6
- [x] T3: 03-statement-client — Database handoff/属性/準備context、台帳/token/statement/marker/execute/result/fetch/EOF/複数結果/出力scalarとcleanup/意味errorを結線し、owned loopbackで通常検証・reviewする。LOB未結線のtemporary Unsupportedは04で解消する
      対象: 新規`client/database/{mod,options,registry,statement,result}.rs`、既存`client/{mod,bootstrap,connection,error}.rs`とphase対資産 — research A1〜A3/A7/A10/F1/F7/F16/F19/F27/F32/F37/F38、architecture C5/C6
      依存: T2
      AC: AC1, AC2, AC3, AC5, AC6
- [x] T4: 04-lob-stream — 同codecの逐次text decoder、LOC台帳登録/inputとoutput token、unit付き有界read/write/truncate/free・長さ/終端/寿命を結線し、全分割点/owned peer/失効の通常検証・reviewを行う
      対象: 新規`crates/ebcdic/src/strict_stream.rs`、既存strict所有入口、新規`client/database/lob.rs`、pure `database/lob.rs`とregistry/row adapter — research A4/F11/F15/F17/F20/F24/F25/F28/F30/F31/F33、architecture C4〜C6
      依存: T3
      AC: AC1, AC3, AC4, AC6
- [x] T5: 05-transaction-cancel — typed設定/commit/rollback、境界前cleanup、PendingOperation/epoch guard/一意ticket/専用control/gate/lease/送信後再利用禁止を結線し、drop/late reply/race/partial writeの通常検証・reviewを行う
      対象: 新規`client/database/{transaction,cancel}.rs`、session/options/registryと既存Exchange — research A2/A3/F5/F6/F21/F26/F32/F38、architecture C5〜C7
      依存: T4
      AC: AC1, AC2, AC4, AC5, AC6
- [x] T6: 06-verification-assets — 全consumerのbounded compiled SQL probe、同OS child所有のstdlib live harness/契約・blackbox回帰、phase/容量語彙sync、公開reference/README/AGENTS/smoke事前buildと後続T6への入口を整え、通常検証・reviewする
      対象: 新規`crates/hostserver/examples/hostserver_database_probe.rs`、`scripts/hostserver_database*`/tests、`docs/reference/native-hostserver-database.md`、`README.md`/`AGENTS.md`/`.aidev/config.yml`と既存examples/support — research A7/A10、design検証/後続workflow、architecture tasks申し送り
      依存: T5
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7
      根拠: 子06のtest-result.md・review.md。正式テスト6,362件（構成別・再実行を含む）、失敗0、独立レビュー指摘0。実ホスト確認は親の統合へ。

## 親の統合着地

全子review後、親統合testで前記の最終snapshot/両OS/Sourceとnative2fresh/GUIを行いtest-resultへ証跡を記す。子単独のmock合格を安全live/全体合格へ補完しない。結合起因の修正は該当子codingへ差し戻し、その子test/reviewを再通過する。親正式review/deliverで外側hostserverのT5を完了にし、T6業務/画面結線へ新契約/手順/未確認を引き渡す。program T4はそのworkの未完GUIと正式deliverが済むまで未完了に保つ。
