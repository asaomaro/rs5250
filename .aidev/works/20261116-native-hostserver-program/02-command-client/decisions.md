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

## D5: serviceのprefixと結果の区別を明示する
- 原典: rootが実ACS bundled RemoteCommandImplRemote::runServiceProgram、ServiceProgramCall::run、ProgramParameterを開き、error/return Output専用とsigned VRM閾値/248/7/all-referenceを再確認した。独自scratch helperを2fresh JVMで実行し36条件が一致した（verification/t2-source-service-abi.json）。low-level wrapperの観測でありpublic VRM admissionの実行証明ではない
- Null: Source default nullのpass type1をnativeへ暗黙持込せず、明示Reference2で計測し直した。DS>=6はformat2、Source DS5だけ強制1。nativeは既決の通りDS<6 nullをUnsupportedとする。通常testにJava/vendorを必須化しない
- 結果: host RC!=0はraw CallReplyに残し業務値なし。RC0でも未知envelope/不正mapping/幅はrawを保持したtyped失敗とする。API bytesAvailable!=0ではAPI領域の数値を保持してreturned値なし。API成功時のみVoidまたはinteger/errnoを解釈する。provided/available/errnoの値から未規定の業務成功を推定しない
- 影響: pure PreparedService/ServiceReplyPlanが通常PreparedRequest/CallReplyを利用し、後続clientは同じ単一期限内で解釈する。prefix/name/procedureの秘密はcloneせず所有移譲し、metadataの容量も呼出し予算へ算入する

## D6: T2初回検証の停止点と補強を残す
- 観測: 初回Linux pure18binary/113件は0失敗/0ignored。続くpureclippyがconstant chunks_exact_mutの1件で停止した。compiler/testの失敗と混ぜず、as_chunks_mut::<4>()へ直して再検証する。root原典geometry照合はSource36条件のうちnative32一致/DS5 Null4拒否であり実通信の証明ではない
- 補強: rootの差分読解で、return formatの通常試験がenumへのTryFromを検査する一方、wire_value期待値を同じproducerから取っていた。wire0/3と容量4/8を定数で直接検証してからmutationを行う。独立点検とは別のroot検証であり、その件数へ混ぜない
- 影響: Source.freezeを維持して独立R1結果を先に記録し、その後上記だけを直す。設計/公開scopeは変えず、初回失敗を成功結果へ上書きしない

## D7: T2 pure ABIとraw keeperを検証して着地する
- 実装/所有: PreparedServiceのinto_partsはServiceReplyPlan/BindableRequestをnoallocでmoveし、ServiceReplyPlanが通常ReplyPlanを単一所有する。ProcedureName/入力をmoveし、固定targetとuser名のjob codec/7prefix/全引数/metadata/frame/論理量/累積保持量を新規heap確保前に検査する。typed解釈はzeroizing stack23+8で行い、失敗してもCallReplyを保持する
- 証拠: verification/t2-{linux,windows}.json。両OSともpure18binary/113件、client19binary/162件、Node無しcompiled client19binary/162件が各0失敗/0ignored。両構成clippy/examples、Linux fmt/pure/workspace check成功。pureはclientに内包され、Node無しも同じ試験の再実行なので合算しない
- 反証/点検: t2-mutations.jsonの12種を全て行動試験の失敗で検出し、原文復元後program_service8件が成功。wire0/3・容量4/8、Output専用、空引数alignment、Reference、capability、API拒否、errno、幅、user output mapping、固定target先行拒否を対象とした。独立R1/R2は各0件。初回clippy停止/root試験補強はD6/t2-initial-checkに別記した
- 限界/引継ぎ: これはpure ABI契約でありnative業務接続/GUI/全consumerの証明ではない。T3/T4で同じ認証済みsocket/guard/単一期限へ結線し、後続親統合で実機を検証する。Windows OS由来write stallとmac実機は未確認のまま

## D8: host応答の保持と接続dispositionを分ける
- 背景: 有効terminal replyのfatal/未知RC/Unsupportedを固定ClientErrorだけへ畳むとraw返信を失い、architectureのhost拒否はCallReplyで保持する契約に反する。rootは実ACS processReturnCodeを再読し、771/1025の例外はdisconnect無し、1024/1280/1281は通常returnであることも再確認した
- 決定: native OperationReplyはCallReplyと独立のReady/Closed dispositionを持ち、deliveryはReplyReceived。既知再利用RCかつSupportedだけguard.finishし、fatal/未知RC/保持可能Unsupportedはguard.dropしてClosed結果とrawを返す。malformed/corr/限度/期限はConversation(ClientError)としてClosed。正常preflight ProgramErrorはInputで既存接続を変えない
- open: Connectionをconsumeするため失敗時はclosed契約のOpenErrorとし、解析できたAttributesReplyがあれば同時保持する。wrong service/malformed等の属性無しと区別する。既存ClientErrorのClosed固定契約は広げない。metadataはReadyからの借用で、closed後の返信はOperationReplyが所有する
- 影響: 承認済みraw/typed/guard設計の公開表現を具体化したものでscope追加ではない。Java例外互換や自動再送を導入しない。通常RC集合0/256/260..264/771/1024/1025/1280/1281、その他はclosedをpeerで反証する。実機での未確認RC形を架空の成功として記録しない

## D9: command入力は未pollのfutureでも消去ownerへ入れる
- 背景: pure prepare_command(String)は同期入口で即Zeroizingに包むが、async fn run_command(String)では最初のpoll前はplain Stringをfutureが保持する。closed/capabilities未対応/期限の早期拒否もprepareへ渡す前なら通常dropになる
- 決定: public run_commandは呼出し時点でowned StringをZeroizingへ入れ、そのownerをasync futureへmoveする形を採る（callerは通常の.await）。pure prepareへ引き渡す瞬間だけmem::takeし、以後はpure側ownerが消去する。unpolled drop/早期失敗/取消に本文を残さない
- 限界: callerが作成した別コピー/allocator/OSまでの消去を保証するものではない。Parameter/typed nameは既存SecretBytes ownerのdropをそのまま使い、秘密をformat/cloneしない
- 影響: native公開APIの所有具体化であり、旧API互換やStringコピーを増やす変更ではない。deadlineは実async操作開始時に一つ作り、全preflight/await/decode/最終復帰で共有する

## D10: 明示closeはその操作自身のdeliveryを保持する
- 観測: rootが初期T3実装を読み、CommandClient.closeのat_least(ReplyReceived)が過去の認証/業務応答を独立closeへ混ぜていると確認した。rootの「既存Connection.closeは混ぜていない」という初期説明も現物と食い違い、再読で同じfloorが既存にもあると訂正した
- 根拠: docs/reference/native-hostserver-client.mdの実行契約はbootstrapと明示closeを独立の期限/操作とし、EndJobはACKを待たない。frame送信/終了はNotSent/PossiblySentの知識であり、close受信replyの事実は存在しない。bootstrap内close失敗時に親のattributes/sign-on返信知識を保つat_leastとは別である
- 決定: 明示Connection.close/CommandClient.closeの二つだけはclose-local ClientErrorのdeliveryをそのまま返す。親bootstrap操作のat_leastは維持する。T1の「元のclose契約不変」はraw0/normal counter分離/EndJob/no-ACK/消費所有を保つ意味であり、誤ったdelivery floorを残す理由にしない
- 影響: T3の既存connection対象内のpaired修正として、両ownerの送信前close失敗と実peer EOFを回帰化する。OS RSTのタイミング推測やremote job終了ackの主張を使わない。新しい事実に矛盾したroot初期読解を破棄し、履歴としてここへ残す

- T3予定外探索の計上: 既存closeのdelivery floorが想定に反していたため、rootが既存公開手順とH1 decisionsへ調査し直した1回をunplanned_lookupsへ加算する。authorの内部探索とは別で、本子T1/T2は各0回

## D11: decode成功をReplyReceivedの境界に戻す
- 指摘: 独立T3 R1がmust1を返した。初回Linux pure113/client175/Node無し175は通ったが、malformed peer自体も誤ったReplyReceivedを期待していたため仕様の証明になっていなかった。parent architectureとH1 bootstrap::checked_decodeを現物確認した
- 修正: 属性/業務ともdecode前と失敗時はPossiblySent。decodeが成功した場合だけpostdecode/final deadlineへReplyReceivedを渡す。有効fatal/未知/Unsupportedのraw keeperとは区別する。初回行列はverification/t3-initial-linux.jsonに保持する
- 回帰: 既存open testを正常fatal/相関違い/構造不正/返信保持予算超過へ拡張、業務malformed/cancel testも返信予算超過を加えた。追加試験の最初のcompileでrootがProgramLimits importを漏らしE0433 2箇所を出したが、import追加後にpeer8件は0失敗で成功した。compiler失敗をmutation成功に数えない
- 影響: R1を記録してから修正し、R2へ凍結差分を渡す。意味の変更は受信完了解釈の境界を承認済み契約へ戻すもので、scope追加/自動再送ではない

## D12: T3の単一会話ownerを両OSで検証する
- 実装: 認証済みCommand socketの属性通常corr1、effective cap共有、public preflight→outer guard→H1 Exchange→fresh reply budget/decode→最終期限→Ready復帰を結線した。通常Input拒否はsocket/counter不変、有効fatal/未知/Unsupportedはraw付きClosed、malformed/限度/期限はclosed error。T1 temporary expect2itemは撤去し、3Phaseの既存probe formatterも同期した
- 証拠: t3-linux/windows.jsonで両OS pure19binary/113件、client20binary/175件、Node無しcompiled client20binary/175件が各0失敗/0ignored。pureはclientの内包、Node無しは同じ実行物の再実行なので合算しない。両構成clippy/examplesとLinux fmt/pure/workspace checkが成功。追加は公開peer8/private guard4/既存close1の13試験
- 反証: t3-mutations.jsonの15種が全て行動失敗で検出され原文復元済み。認証version/effectivecap/入力error分類/未poll消去/RC771と未知/unknown tail/raw属性保持/decode失敗delivery/期限とguard/二つのexplicit closeを対象とした。復元後client内部28＋公開peer8が成功。試験用allocatorは対象の生存するinitialized prefixだけを解放直前に観測し、製品には含めない
- 点検/履歴: R1must1→D11の修正→R2指摘0。初回175成功も誤期待値の履歴として保持し、root追加testのimport漏れE0433も分けて記録。rootの予定外探索は既存close deliveryの1回、author内部探索0。本子の累計unplanned_lookupsは現時点1
- 限界: 実機で全RC/異常wireを観測したわけではなく、RC制御フローはactual ACS直読、通常試験はsynthetic peerである。native business/GUI/全consumerは後続/親統合。Windows OS由来write stallとmac実機は未確認。T4は同じguard/期限の内側でServiceReplyPlanの型解釈まで完了させる

## D13: serviceを同じguardの型解釈まで結線する
- 実装: call_serviceはnative typed入力とServiceOptionsからT2のplanをprepareし、同じOperationGuardが既存ReplyPlanをborrowして共通executeへ渡す。pure planをconsumeする型解釈/postdeadlineの後だけfinishする。ServiceOperationReplyはServiceReply/raw/value_resultとReady/Closed、ReplyReceivedを別に保持し、API拒否/errno/整数から業務成功を推定しない。PhaseはProgramを再利用し新probe/再認証/socket/IASP/retryを足さない
- 証拠: t4-linux/windows.jsonで両OS pure19binary/113件、client20binary/179件、Node無しcompiled client20binary/179件が各0失敗/0ignored。両構成clippy/examplesとLinux fmt/pure/workspace check成功。4追加試験は既存helpersを再利用したpublic peer3/private typed deadline1。既存内包/同一再実行は合算しない
- 反証: t4-mutations.jsonの8種が全て行動失敗で検出され原文復元済み。入力error分類/options維持/受信状態/期限再設定の禁止/型解釈前のguard返却禁止/typedErrのReadyとraw保持/fatalClosedを対象にした。復元後guard5/公開peer11が成功。独立R1は0指摘、予定外内部探索0、本子累計lookup1を維持する
- 限界: private CPU遅延は同期限と実peer EOFを観測するもので、OSによる即時CPU中断の証明ではない。通常業務の実ホストは親統合に残す。T5で横断失敗/公開手順を整え、その後cross/正式test/reviewへ進む

## D14: T5の追加経路とOS上の観測限界を分ける
- 実装: 新6試験（public4/private2）とcfg(test)の最小helper2つを追加。production規則/公開入口は変更せず、既存の期限/相関/guard/消去を公開command/program/service経路で反証する。二つの公開手順を現行consumer、7prefix、raw/error/disposition、予算と期限へ同期した
- 初回失敗: Windowsのqueued旧返信testはpeerが次要求を必ず読めると仮定し、10054で1件失敗した。未読tailを残してclientが閉じる際、in-flight要求のpeer到達を主張できない。queued経路は最大55byteの観測prefixとEOF/resetを検査し、別のlate経路は次要求を確実に読んでから古い相関を返す二経路へ修正した。product規則は変更していない。初回記録はt5-initial-checks.json、修正後R2は0指摘
- 文書例: 手動rustc外部リンクを2回試したがE0463で成功しなかった。依存artifact配置の推測をやめ、実際のRust断片を外部Cargo consumerでLinux/Windows各offline/locked checkし成功した。これは型検査であり実行/接続証明ではない。temporary manifest/lockだけを使い、productのCargo.lockを変えていない
- 最終行列: t5-linux/windows.jsonで両OS pure19binary/113件、client20binary/185件、Node無しcompiled client20binary/185件が各0失敗/0ignored。両構成clippy/examplesとLinux fmt/pure/workspace check成功。内包/再実行は合算しない。t5-mutationsの7種は全て行動失敗で検出され原文復元済み。復元後client内部31/公開peer15が成功
- 反証の範囲: 旧相関、partial EOFのdelivery、receive期限の再設定、counter wrap、write attempt、早期文字消去、失敗guardの誤復帰を対象とした。counter factory未到達は既存H1のCell観測回帰と組み合わせる。8bytes＋Pendingは既存test-only注入で、Windows OS由来stallへ読み替えない。実機/GUI/定義/PCML/remote job終了ackはこの試験の合格に含めない
- 工程: T5独立R1/R2とも0。本子のunplanned_lookupsは1（T3 close再調査）のまま、author内部追加探索0。全taskのlocal commit後にcross/正式test/reviewを実施する

## D15: 同一source行列と正式起動を根拠に子reviewを閉じる
- test: a570afaと一致する125 tracked own入力のsnapshotを取り、T5の最終両OS package/Node無し行列を採用した。追加workspace/SCS examples buildと専用Xvfbのaidev smoke2本が成功。正式test段階で185を再実行したとは記録せず、parent全体/安全実機を合格に含めない
- review: family coverage AC7/7・gap0を確認し、rootの5観点と独立正式R1の0指摘で通過。AC6は予算/秘密/依存境界、AC7は親最終検証へ分けてtest-resultの対応を明示した。task内で直したmust1は正式reviewの件数へ混ぜない
- 影響: walkthroughを残し、CLI review承認でcursorを子03へ進め、親tasks T2だけを同期する。全parent AC/親hostserver T4/global移行完了は未完了。local meta commit後に子03のtasksを続け、途中push/PR/子deliverをしない
