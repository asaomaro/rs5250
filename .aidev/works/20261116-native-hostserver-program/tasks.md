# タスク: native program機能の統合

## 実装方針 / split判定

design/architectureの新規native契約を5 subtaskで実装する。全体は単一の親T4成果であり、部分のpure codec合格を業務呼出しのdeliverとしない。共有するplan/reply/guard/値と複数consumerは結合検証が必要で、明確なproducer→consumer境界がある大規模変更のため、subtaskごとのtasks/coding/test/reviewと親の統合test/reviewを行う。別workへ要件や設計を複製しない。詳細taskは子tasks工程で凍結scope内を分解する。

## 作業順序と依存関係

下の依存に従う。subtaskは親design/architectureを継承し再分割しない。親のチェックは対応する子reviewが承認されたときにrootが更新する。子testは通常unit/contract/mockに限定し、安全live・workspace全体・GUI回帰は親統合testに集約する。親T4のチェックは当workの正式deliver後。

## リスク / 留意点

原典/実機/Cargo/両OS/工程/state/tasks/commitはrootが所有する。internal author/点検だけ委譲可能。各実装taskごとに検証・独立taskcheck・strict・明示stage・Conventional Commit・clean確認後に次へ進む。途中push/PR無し。各子のcrossと正式test/reviewはtaskcheckで代用しない。

Source数値表は当親researchが単一の起点。追跡fixtureは合成入力/数値事実だけで、実payload/secret/識別子/vendor表現を入れない。usual CargoはNode/Java/ACS/live不要。既存H1失敗記録と保証限界を消さない。requirements D4のQMHRCVM訂正と未対応境界を子へ引き継ぐ。

## テスト方針

子はLinux/Windows各package/feature/examples（追加したもの）、意味あるmutation、純粋dependency境界/secret表示の通常回帰を担当する。親testはdefault/client workspace、必要exampleの事前build、compiled Node無し、cold buildの必要範囲、private Linux Xvfb/Windows launcher、Source/Linux native/Windows nativeの安全live2反復を検証する。liveは現在job read、無引数標準getter、標準command定義、own QTEMP queueのみで、作成成功後だけ削除/不在確認し、全rawはRAM内だけ。macOSは未確認を明記する。最終公開手順・親/後続入口の照合も親統合test/reviewで行う。

## タスク（子scopeの正典）

- [x] T1: 01-pure-program — strict text、純粋な名前/能力/予算/秘密値/63桁数値、RLE、要求/返信/全message codecを実装・通常検証・reviewする。公開async consumerやXML parserを先に作らない
      対象: `crates/ebcdic/src/codec.rs` `Codec`/新規strict、`crates/hostserver/src/{wire,secret}.rs`/新規program基礎module — research A1/A4/A5/A6/A8、architecture C1..C4
      依存: なし
      AC: AC1, AC3, AC6
- [x] T2: 02-command-client — 認証VRMの引渡し、属性通常counter、PreparedRequest/OperationGuard/OperationError、command/通常program/service-programと失敗時close/host拒否後再利用を実装・通常peer検証・reviewする。高位definition/queue/PCMLはまだ結線しない
      対象: `crates/hostserver/src/client/{bootstrap,connection,error,mod}.rs`/新規client::command、program::service — research A2/A3、architecture C5/C9/C10
      依存: T1
      AC: AC1, AC2, AC3, AC5, AC6
- [x] T3: 03-command-consumers — bounded共通XML、CDML取得/tree/型付きCL構築/接続内snapshot再利用、QMHRCVM/RCVM0200/action/key validity/waitを共通program/guardへ結線し、通常peer/境界検証・reviewする。QMHRCVPMや共有queue作成APIを追加しない
      対象: 新規`program::{xml,definition,cl,message_queue}`、`client::command` — research F11/F15/F16/F21/L4/L5/L7、architecture C6/C7
      依存: T2
      AC: AC1, AC2, AC3, AC5, AC6
- [x] T4: 04-pcml — PCML grammar/schema/参照・循環/能力/入力plan/返却layout/値公開を実装し、同じprogram/service/guardで実行する。対応外を通信前拒否し、全通常回帰・reviewを行う。外部探索/旧JS値wrapper無し
      対象: 新規`program::pcml::{parse,compile,layout,value}`、`client::command` — research F12..F14/F19/F20/N4/N7、architecture C8/C9
      依存: T3
      AC: AC1, AC2, AC3, AC4, AC5, AC6
- [ ] T5: 05-verification-assets — 全consumerを使うbounded compiled probeとblackbox/横断失敗回帰、公開reference/README/AGENTSと後続入口を整え、通常検証・reviewする。実データを出力する診断やNodeを製品試験へ追加しない
      対象: 新規`crates/hostserver/examples/hostserver_program_probe.rs`/tests、`README.md`/`AGENTS.md`/新規`docs/reference/native-hostserver-program.md` — research A1..A10/L1..L10、architecture tasks申し送り
      依存: T4
      AC: AC1, AC2, AC3, AC4, AC5, AC6, AC7

## 親の統合着地

全子review後にparentへ戻り、ここに記した統合testと正式reviewを行う。子のunit合格を実機/全OS結合合格へ読み替えない。統合で変更が必要なら該当子codingへ戻し、その子test/reviewを再通過する。正式deliverでのみ親hostserver T4台帳を完了へ同期する。
