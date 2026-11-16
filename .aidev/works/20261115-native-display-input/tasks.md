# タスク: native欄入力とREAD応答

## 実装方針
design/D6–D12とarchitectureを正典に、既存private Frame/累積Ledgerを保って標準input/完全READを組み立てる。新規product current-onlyであり、旧API/設定/保存/初回移行のadapterを作らない。Sourceで測定した通常目標とD7の情報保持差は分けて試験する。

split判定はD12のとおりsubtask無し。下の依存順にrootが一件ずつ進める。実装の委譲は同じ一taskだけで、rootが原典/実測・task check・state/チェック更新・stage/commitを持つ。サブエージェントへ一次照合や実機/Windows/GUIを委譲しない。

## 作業順序と依存関係
下の`依存:`が正典。共有するcore state/保存/返信を先に置くことで、文字編集とAIDの統合時に別のtext ownerや仮返信を作らずに済む。private helperは先に通常試験できる状態にし、公開inputの未実装操作をAccepted空効果にしない。

各taskの最終手順は、そのtaskの意味あるnative検証→`aidev taskcheck`独立点検→指摘修正/必要再検証→tasks/判断/点検記録→`verify --strict`/差分確認→対象を明示stage→local Conventional Commit→成功とclean確認。途中push無し。後続taskの変更を未コミットの先行taskへ混ぜない。

## リスク / 留意点
- source dispatcher bool/keyProcessedはnative受理結果ではない。entry比較ではF33の除外範囲を使う
- READは命令時点で生成。prefix/ackのreplyを再送しない。GDS8/13..17も現在native parserと同じUnsupported境界を持つ
- input Scalar Twoと受信WireUnit Four、legacy幅とUnicode幅、Host fallbackと真正UTF16返信を混同しない
- runtime master/exitとFFW集合、Sysreq全frameとWEC subset、native partialと全global FFTの復元を区別する
- Work/Working/Retained/Effects/ReplyBytesは同callで累積。exact-capacityのcount→emitを使い、allocation後の上限検査にしない
- docsやコメントの参照は元repo条項のcomment-provenance/paired-artifact-sync、測定はmeasurement-sanity、固定と書く回帰はverify-by-mutationに従う。rootが必要な原典を直接開く
- 秘密envを読まない。actual payload/返信/hashはRAMのみ。ACS/Java/Node/元repoを製品/通常テストへ入れない

## テスト方針
taskごとは対象tn5250のunit/integrationとfmt/build/examples/clippyを必要な変更範囲で実行し、失敗原子性・秘匿・予算の実保証を確認する。新規stateは保存/clear/WCC/ackの対になる経路も試験する。数値fixtureはsyntheticのみ。

T10はLinux/Windows workspace全検証/compiled Nodeなし/probe/live RAM2回、既存launcher/SCS native回帰を実行し、その結果とsource fingerprintをtest工程で照合する。正式testはT10の最終sourceと同一なら十分新しい結果を再利用し、根拠/時刻/差分を明記する。新変更/失敗/未解決があれば対応箇所を再実行する。binary数/case数/step数/2経路を混ぜてpass数を水増ししない。実UI/IME/host受理は今回未確認のまま後続へ残す。

## タスク
- [x] T1: 共有transaction・入力status/予算とruntime状態・current-only保存v2の基盤を整える
      対象: `crates/tn5250/src/datastream/mod.rs::DisplayState`, `apply.rs::Trial/publish`, `frame.rs::Controls/FrameField/retained_bytes`, `control.rs::clear_format/reset_mdt`, `field.rs::start_field/restore_fields`, `saved.rs::Selected/plan/encode/restore`, `limits.rs::Ledger`, `transaction.rs`（新規）、既存display docs/試験 / 根拠: internal-anchors §1/3/6/9、F7/13/24–27、architecture 共通transaction/現行native保存
      依存: なし
      AC: AC1, AC4
      検証: 既存表示/保存/継続の回帰、status同時点、v2 flags/exit/master、start0/partial範囲外・malformed current-only、exact/one-less/overflow/clone前拒否。まだinput成功stubを公開しない
- [x] T2: field READ-all/modified/即時の完全logical返信serializerを実装する
      対象: `crates/tn5250/src/datastream/reply.rs`（新規）、`effects.rs::Effect/Effects`, `protocol/gds.rs::build_record`（利用）、`model.rs::Bytes`（利用）、`screen/field.rs::FieldSpec` / 根拠: F5–8/14/17/23/29/35、architecture 完全READ count/emit
      依存: T1
      AC: AC1, AC3, AC4
      検証: numeric ReadReply/ReturnLength目標、all/master false/modified/SBA/signed/null/transparent/bypass、Unicode fullscalar/真正wireunit、maxReturn/宣言外sentinel/奇数不足/65535境界、ReplyBytes/Working/Work/effectとrollback/秘匿。private helperを直接試験し公開型の仮互換を作らない
- [x] T3: screen READと受信命令時点/pending Aid footerへ完全返信を結線する
      対象: `crates/tn5250/src/datastream/reply.rs`, `apply.rs::apply_record/dispatch/publish`, `control.rs::command/immediate/finish`, `write.rs::preprocess/finalize`, `text.rs::translate`, `effects.rs::ReadKind/ReadRequest`（置換） / 根拠: F9/11/19/22/24/32、internal-anchors §4、architecture READ時点
      依存: T2
      AC: AC1, AC3, AC4
      検証: 6screen READ/neutral grid/normal+alternate/NLS/literalFF、READ→WTD→READ、GDS6/7前処理/latch差、13..17 header、後段失敗/投影失敗、WEC suspend/ack prefix再送無し。完全対応後に旧intent型を撤去しwire escape一度を確認
- [x] T4: scalar入力の幅・case・codec・span planを数値目標から実装する
      対象: `crates/tn5250/src/datastream/input/character.rs`, `input/tables.rs`, `input/edit.rs`（新規）、`unicode_width.rs`（共有）、`screen/character_class.rs`/`validation.rs`の必要primitive、`frame.rs::PhysicalCell` / 根拠: F16/17/20/21/23/28–31、architecture EditPlan
      依存: T3
      AC: AC1, AC2, AC4
      検証: 全65536unitのwidth観測、1190uppercase pair、5CCSID/scalar/monocase/SPACE/controls、補助scalar Twoと受信Four、真正plain Encoding拒否/Unicode fallback、Typed Debug秘匿、planの非破壊性と費用。通常テストの原典依存無し
- [x] T5: SBCS/Unicode欄の上書き・挿入・削除・消去とMDTを実装する
      対象: `crates/tn5250/src/datastream/input/edit.rs`, `field.rs::effective_input_len`, `frame.rs::FrameField`, `write.rs::finalize`, `projection.rs` / 根拠: F15–17/29–31/34、architecture EditPlan/文字表現
      依存: T4
      AC: AC2, AC4
      検証: 受信と同じprivate stateから編集、first/second/four-span、mixed narrow/wide/supplementary、insert trailing空き/fit、wholecell role/属性保持、maxReturn追加拒否、hidden欄宣言/span秘匿、MDT/master/start0、失敗時旧text/型保持。source stale role/半surrogateとD7差を別fixtureへ記録
- [x] T6: Only/Pure/Either/OpenのDBCS編集と局所SOSI再配置を実装する
      対象: `crates/tn5250/src/datastream/input/edit.rs`, `input/edit/dbcs.rs`（同ownerのprivate局所planner）、`input/character.rs`, `frame.rs::DbcsRole/PhysicalCell`, `control.rs::erase_one`等shared primitive / 根拠: F16/20/23/28/30/31/34、architecture Open局所patch
      依存: T5
      AC: AC2, AC4
      検証: 5CCSID/modeのentry目標、DBCS pair/SOSI/末尾/second slot、Either両方向切替/拒否前値保持、Open narrow↔wide/隣接run/insert/Delete/erase、PureとOnlyのspace/Null/dup、bounded failure/secret/retained。continued等未対応を明示拒否
- [x] T7: 欄移動・完了・mandatory/adjust/checksum/auto-enterの共通規則を実装する
      対象: `crates/tn5250/src/datastream/input/navigation.rs`, `input/validation.rs`（新規）、`screen/reference.rs`/`screen/validation.rs`のbudget共有primitive、`frame.rs::Controls/FrameField` / 根拠: F10/15/24/27/34/35、internal-anchors §2/3、architecture モジュール
      依存: T6
      AC: AC2, AC4
      検証: Tab/BackTab/Home/End/Newline/方向/MoveTo、mandatory離脱/完了→cursor/error、signed/plus/minus/right-fill/Mod10/11/entry/start0、exit_ready/field_exited別寿命、Dup/FieldMark/auto-enter。nested helperのWork reset無しとatomicityを確認
- [x] T8: typed input入口とAID/pending/error-help/Resetの完全返信を統合する
      対象: `crates/tn5250/src/datastream/input.rs`, `input/aid.rs`（新規）、`mod.rs::DisplayState`, `transaction.rs`, `control.rs`/`apply.rs`のpending/WEC、`aid_keys.rs::AidKey`（利用） / 根拠: F1–4/6/15/18/24/25、architecture 公開型/transaction
      依存: T7
      AC: AC1, AC2, AC3, AC4
      検証: 公開typed API→private edit→masked Applied/status、Ignored/Rejected/Err区別、lock/help/Reset/方向、37AidKey/各pendingREAD/queuedfooter/SOH-PF、operator error packetとWEC error文字4byte非公開、送信/投影失敗rollback/continuation Busy。SysReqはT9まで明示Unsupportedで空成功にしない
- [x] T9: Sysreq snapshot/overlay/復帰とhost format・受信CU/WEC・保存・理由付き継続の横断状態寿命を完成する
      対象: `crates/tn5250/src/datastream/input/sysreq.rs`（新規）、`input/aid.rs`, `transaction.rs::Aux`, `mod.rs::owned_bytes`, `control.rs::clear_unit/write_error`, `apply.rs::publish/acknowledge_message`, `saved.rs::restore`, `reply.rs`/`field.rs`/`projection.rs`のborrowed formatとphysical-bound核、`screen/field.rs`のprivate shape核、`tests/display_foundation.rs`の既定上限契約/既存display上限表、probe Progress exhaustiveness / 根拠: F24/26/27/30/F102–F106、D46–D49、architecture Aux/復元表/予算
      依存: T8
      AC: AC1, AC2, AC3, AC4
      検証: 開始/X/Enter、Reset/他Aid、normal/alternate/BMP/補助Unicode/fullrole、current master保持、CU/WEC先行解除、overlayへのWTD/READ、通常message BusyとSysreq WTDの理由付き待機/同trial再開、current/Snapshot/Detached host table alias、nativeSaved v2のactual physical bound、3表nonDisplay union、full/inactive/FFT/selected controls/lockの復帰、retained/working exactとallocation failure rollback。ここで全公開対象のUnsupported placeholderを解消しscope外だけ残す
- [x] T10: bounded compiled probe/数値fixture/手順を整備し、両OS・実機RAM比較と統合回帰を完了する
      対象: `crates/tn5250/examples/display_probe.rs`, `crates/tn5250/tests/`合成fixture/契約試験、`docs/reference/native-display-input.md`（新規）、既存native display/wire/screen docs、cross D51の`control.rs::reset_mdt/erase_one`・`input/sysreq_tests.rs`・`tests/data/display-inactive-wcc.json`、`.aidev/works/20261114-rust-webview-migration/tasks.md`後続境界、当work測定/判定記録 / 根拠: F18/全観測・internal-anchors §7、architecture tasks申し送り
      依存: T9
      AC: AC1, AC2, AC3, AC4, AC5, AC6
      検証: Linux/Windows fmt/build/examples/test/clippy、compiled Nodeなし全binary＋入力reply replay、launcher/SCS必要native回帰、actualACS/replay/native2接続RAM比較/postgate転送0。未対応拡張/host受理/Session/UI/IME等の未確認を明記、task跨ぎcross独立点検とtargeted mutation証跡、diff/strict/最終source fingerprintを記録。formal test/reviewはこのtaskのcommit後に別工程で実施

- [x] T11: review R1のglobal EraseInputを実physical ownerへ同期し、inactive Unicode欄のpanicを修正する
      対象: `crates/tn5250/src/datastream/input/edit.rs` のEraseInput/whole-glyph/MDT、`input/edit/dbcs.rs`の消去計画/適用、必要なprivate Frame helper、`input/sysreq_tests.rs`・関連回帰、公開referenceと本workの判定記録
      依存: T10
      AC: AC2, AC4, AC6
      検証: 公開resize/Sysreq/restore/Reset/EraseInputの有効setupで旧実装panicを確認、原典のglobal modified消去を2JVM/別入口で確認、Only/Either/Pure/None・active/inactive/境界跨ぎ/秘匿/予算/rollbackを回帰、targeted意味変異/独立task点検、両OS全検証と必要smoke。formal test/reviewを再実施して未解消0後にdeliver
