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

## D3: handoffのeffective frame capをpreflightと受信で共有する
- 背景: H1 WireLimitsがcaller指定で1MiB、ProgramLimitsが16MiBの場合、transportだけをminへ下げると2MiB要求をpure prepareが受けてlease後にsend limitでclosedとなり、Inputエラーで既存接続不変の契約を破る
- 決定: CommandPartsはmin(existing H1 cap, requested cap)を数値で渡し、後続CommandClientのProgramLimits.FrameBytesも同じeffective値へ下げる。受信prefixだけでなくpreflightにも使い、capを自動で上げない。T1既存接続/limitsアンカー内の具体化で予定外探索ではない
- staging: private CommandParts/into_command_partsは実consumerがT3まで存在しないため、この2item限定で理由付きtemporary expect(dead_code)を許す。testで実behaviourを検証し、T3で必ず撤去する。公開raw streamや互換stubへ置換しない

## D4: T1の検証を接続所有とprefix制限へ限定する
- 実装: 認証済みversionを再取得せず保持/移譲し、Command専用handoffはeffective capを返す。上限を下げる際もparameter/diagnostic上限を保持する。無効入力/wrong serviceはconsumeしたsocketを閉じ、正常counterとraw0 closeは別に維持する
- 証拠: verification/t1-{linux,windows}.json。両OSのclient18binary/154件、同じcompiled testsのNode無し再実行154件が各0失敗。Linux pure/workspace checkと両OSclippy/examples成功。通常と再実行は合算しない
- 補強: 本体変更後の全154件行列に続き、handoff testだけを要求値の大小両方向へ拡張し両OSで1件再実行（WindowsはNode無しも1件）。mutation10種を全て行動失敗で検出し復元、Linux connection12件と6service認証1件が復元後成功。fmt成功。内部独立点検R1/R2は各0件
- 限界/引継ぎ: 本taskはnative業務接続/GUIの証明ではない。T3でeffective capをpure preflightへも適用し、2itemのtemporary expectを撤去する。Windows OS由来write stallは未確認のまま
