# 決定記録

## D1: 凍結されたconsumer scopeを5taskへ具体化する
- 背景: 子01のstrict/値/要求/返信が正式review済みとなり、親tasks T2の依存が満たされた。新しい要件や子scopeを追加する工程ではない
- 決定: 接続handoff→pure service ABI→command/program owner→service結線→横断失敗/手順の5taskとする。pure ABIとhandoffは独立だがroot検証/commitを直列に行う。codeに未使用stubを作るためだけの分割はしない
- 制限: 高位definition/queue/PCML/probe/UIは後続/親。parent design/architectureを複製せず継承する

## D2: 子01で確定した属性/所有/予算をconsumerへ引き継ぐ
- 原典/証拠: 子01 D13/D14/D15、parent D10、rootが再読した実RemoteCommandImplRemote::processReturnCode/runServiceProgram、ServiceProgramCall::run。Source error prefixはOutput、alignmentはuser引数非空だけで、NativeIntegerはwire3/8byte戻りである
- 決定: 既存Connectionの認証versionを移譲し、受信frame capをbody確保前に制限する。Inputは未送信/既存接続不変、ConversationはClosed。consumeするopen/closeの失敗は別契約として明示する。Sourceの正常host拒否/警告とfatal/未知を区別し、Supported envelopeだけで再利用を決めない
- 資源/期限: 一つのpublic操作の全送受信/同期処理/型解釈/最終復帰に同じabsolute deadlineを用いる。Program Budgetはrequest/replyフェーズを分け、reply rawはfresh保持予算へ1回計上する。H1通信量の32MiB/64frameは別の限界として維持する
- 限界: 例外の全実wire、全host版、Windows OS write-stall、mac実機は未確認のまま通常peer/注入との境界を記録する。期限/cancel後のremote rollback/remote job終了ackを約束せず、local closeと完了不明を扱う

- tasks R1内部点検0後、rootが実物の既存client probe::phase_nameの閉じたmatchを確認した。T3のPhase追加に伴う対になるformatterを対象へ明示し、新business probeは子05に残す。coding前のアンカー具体化でありscope拡張や未使用互換aliasではない。変更後tasksをR2で再点検する
