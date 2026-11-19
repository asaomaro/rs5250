# 判断記録: native database

## D1: GUI条件待ちの間、独立するSQL workをfull×autonomousで始める
- 背景: 利用者は全移行taskの自律継続、Node.js排除/Tauri採用、新規利用者向けで旧互換/移行処理不要、Windows必須、各task local commit/最後だけpushを指定している。native-hostserver-programはbf57a73にSource/native実機と全体回帰をcheckpointしたが、Windows Screen-saver/入力拒否5でGUIと親test/review/deliverが未完了である
- 決定: 外側20261116-native-hostserver/tasksの作業順序とT5を正典とし、deliver済みT3 clientにのみ依存するdatabaseの要件/調査を進める。program完了へ依存させず、逆に条件不足のT4を完了へ書き換えない。新規workはfull×autonomous、追加必須判断が出るまで既承認の範囲で進む。GUI解除を確認したら追加許可無しで保留検証へ戻る
- 理由・代替案: 同tasksは条件不足のとき着手可能な独立task先行を明記する。SQL protocol/値/LOB/transactionと取消/副作用は未確定で、lightの振る舞い不変条件を満たさない。charter.mdは存在せず紐づけ確認は不要。新work/工程/承認はCLIで記録し、workの日付はCLIが生成した20261117をそのまま使う
- 影響: dependsOnはnative-hostserver-client/base/ebcdicだけとし、未完了の全体hostserverを依存にして循環させない。rootがACS/外部一次資料/実機/Cargo/両OS/工程/commitを所有し、委譲は内部doccheck/内部Rust authorとread-only点検だけ。途中push/PRなし、元repo/vendor/秘密は追跡しない

## D2: 要件を詳細仕様と混同せず、actor/価値とACを対応させる
- 背景: 既存sourceのService::Database/認証済みConnectionとSQL module不在をrootが確認し、外側T5/Source索引だけを起点に要件を書いた。文書独立R1は指摘0だったが、~~rootが必須のユーザーストーリー節の書き落としを発見した~~（D3で撤回）
- 決定: ~~業務開発者/大きい値の利用者/運用・workflow開発者の3storyと価値を補足し、AC1〜AC7をID参照した~~（D3で重複を撤去）。R1の0件をroot自己補正へ加算せず、補足後の内部一貫性をR2へ戻す
- 理由・代替案: ユーザーの継続指示と外側凍結scopeから要件は決められ、現時点でSQL利用の新たな必須判断は無い。ただし詳細SQLDA/LOB/transaction・取消/数値/CCSID/予算/安全liveは未確認であり、原典調査前に実装方式を断定しない
- 影響: requirements独立点検を通してからlocal commit/clean確認し、researchへ進む。通常Cargo/compiled試験へACS/Java/Node/live依存を持たせず、vendor/実wire/秘密はリポジトリに入れない

## D3: 実在するstory節を正典にし、rootの重複追加を撤去する
- 背景: 独立doccheck R2はshould1を指摘した。現物requirementsには既にUS1〜US4の4storyがあり、rootが追加したUS1〜US3との二重定義になっていた。D2の「欠落」は現物と矛盾するため撤回する
- 決定: 元の4story/価値/AC対応を維持し、rootが追加した二つ目の節だけを撤去した。heading1箇所・US1〜US4各一意・story側AC集合と完了条件AC1〜AC7の一致を機械検査した
- 理由・代替案: 点検結果は修正前にfindings1としてCLIへ記録済み。maxDocCheckRounds=2を超えて新たな第三roundを回さず、最小補正とroot照合を記録し、次工程/正式reviewでなお再点検できるよう履歴を残す。R2の指摘を0へ書き換えない
- 影響: 上流根拠/Scope/公開contractは変えない。要件を承認してlocal commit/clean後、詳細未確認をresearchへ引き渡す。GUI保留のprogram workと外側T4は未完了を維持する

## D4: 原典のheader事実と不確かなdecompileを分ける
- 背景: rootがactual ACS JTOpen21.0.6のDBBaseRequest/Reply、SQL request、SQLCAとJDBC実行ownerを開いた。Connection/PreparedStatementのabstract名だけでは実行順序の根拠にならず、Implを読む必要がある。DBBaseRequest.writeはCFRがunstructured/GOTOを警告した
- 決定: header/CP/操作IDは原典の数値事実として索引化し、RLE writeはactual javap bytecodeと独立synthetic constructor2freshで確認した。5caseは1frame/1flush、logical countを維持し、圧縮採否を観測した。slice outer長はarray20に対しinner8だったが、nativeでも必要かは未確認に残す
- 理由・代替案: 一つのdecompile表示から「圧縮後にplainも送る」と推測せず、実際のbranch335とOutputStream write回数で分離した。原典表現/生byte列/DTD/vendor artifactはrepoに持ち込まず、閉metadataだけをverificationへ残す。source版はmanifestで確認し、実ホストVRMと混同しない
- 影響: Source cancelはfunctional level>=5/opaque server job ID/別control connectionを使う。programの同socket cleanup規則やgeneric guardを機械的にSQL取消へ押し付けず、対象とactive操作、credential/会話の寿命をさらに調査する。現段階はresearch進行中であり、design/SQL native/live成功は未承認・未確認

## D5: 定数クエリーの拒否を独立した観測として保持する

- 背景: Sourceの最初の安全read-only queryが、VARCHAR CCSID1200を含む条件でSQLSTATE22522/code-189を返した
- 決定: 最初の失敗とlocal closeを保存し、2fresh成功へ数えない。VARCHAR CCSID1208の別queryで通常statement/markerの検査を続ける
- 理由・代替案: 認証後のSQL属性・型とCCSIDは別条件であり、host拒否をnetwork再試行で隠さない。本文/実値は記録せずclosed metadataのみ残す
- 影響: research F12とsource-read-initial-rejection.json。native SQL成功や全Unicode型対応の証拠ではない

## D6: Sourceの小数情報欠落をnativeへ取り込まない

- 背景: actual SQLDecimalのscale切捨て分岐を直読し、synthetic入力1.2349→1.234を2fresh pure観測で確認した
- 決定: ACS正典の情報欠落例外に該当する事実として記録し、nativeは要件どおり不正scaleを明示して黙って切り捨てない
- 理由・代替案: 原典に合わせることでcallerの精度を落とす動作は採らない。Source全数値型のclamp/丸めを実測したと拡張しない
- 影響: research F14/source-layout-initial.json。具体的なnative型/検査と公開error契約はdesignで定める

## D7: public Clobの型からhost返却形式を推論する前提を破棄

- 背景: 初回LOB runは原因未分類。後続instrumented tiny/largeでは、helperがgetClobの返却を必ずlocatorと仮定したassertionの失敗を特定した。実際のSQLClobLocator.getClobはmixed CCSIDの内容を取得してメモリー値へ変換する
- 決定: 当該helper前提を破棄し、getObjectのlocatorとgetClobの値変換を別経路として測る。失敗runは残し、後続2fresh成功へ混ぜない
- 理由・代替案: public型とwire formatは同義でない。CLOBを大きくするだけの類推を継続せず、actual getterの原典へ戻った
- 影響: research F16/F17。CLOB lengthはbyte数とUnicode単位を区別し、Source.free後のlocal失効をremote解放ackへ拡張しない

## D8: SQL副作用の研究は宣言成功を確認した同会話の一時表だけに閉じる

- 背景: 値read-only/LOB readは2fresh完了したがupdate count/commit/rollbackは未観測。IBM i SQL programming7.3のp23をrootが直読し、DECLARE表のQTEMP/session専有と終了時除去を確認した。新しい版のweb本文は403で未取得
- 決定: 新規Source database会話でWITH REPLACE無しの固定fixture名VERIFYDBをDECLAREし、成功を確認した場合だけ同会話で行操作/commit/rollback/dropを試す。作成拒否なら既存表へ触らず停止、通信不明なら別会話cleanup/再実行を行わない
- 理由・代替案: 実libraryや既存tableを推測して変更しない。active会話所有の資産に限定し、完了不明とlocal closeを区別する。Source setHoldabilityのactual実装も開き、rollback HOLDと通常rollbackを混同しない
- 影響: 次の安全実機研究用の境界。host挙動・rollback行数・drop結果は観測前に断定せず、native SQLやshared実tableのtransaction保証へ拡張しない

## D9: 一時表のrollback後に行が残る事実を成功した復元へ読み替えない

- 背景: 初回helperはrollback後0又は1rowを仮定し失敗した。細分化した観測と2freshで実際は2rowを保持し、wire hold0/auto-commit false/parser1も確認した。DROP/不存在確認は完了
- 決定: 未確認だったrow数assertionを破棄して観測を記録し、logged表のrollback効果や一時表がNCで開かれた理由は未確認に残す。collectorの古いframe形との不一致も別記する
- 理由・代替案: Source API/要求成功だけでは業務変更の復元を証明しない。Sourceとホストの事実を優先し、表が戻ったはずという推測で設計しない。新規nativeの自動再送やshared実table利用を正当化しない
- 影響: research F21。transaction要求/件数・所有/cleanupは検証可能だが、通常logged表と取消/失効/途中失敗の意味を別に検証する必要がある

## D10: 調査checkpointの内部点検で観測scopeとgetterを明示する

- 背景: 独立read-only内部点検はwire receiptの経路名、LOB shapeのgetter文脈、初回失敗の原因確定時点に3つの修正候補を挙げた。一次事実の検証や正式doccheck/reviewではない
- 決定: wire scopeを単一prepared-markerへ限定し、LOB receiptへ実行helperをrootが確認したgetter文脈を明示した。初回stage1の原因は未分類のままにし、後続instrumented assertionと分けた
- 理由・代替案: 本文の要約から実行経路を補完しない。追加contextはchild出力だったと偽装せずroot注記として保存し、run数/生のclosed metadataは改変しない
- 影響: researchは未完了で承認しない。checkpointは製品実装/正式検証の完了を意味せず、残るLOB write/寿命・取消・値全域等の調査を続ける

## D11: NaN payloadは保持し、LOB input/output能力は分けて調べる

- 背景: Sourceのf32/f64 raw roundtripは2freshでNaN payloadをcanonical化した。一方、定数output LOBの最初のwriteはHY001/-814で失敗し、input-marker writeはまだ測っていない
- 決定: nativeのfloat bit保持要件を維持する。LOB writeは出力locatorとmarker由来input locatorを区別して一次資料/実測を続け、未到達のtruncate/appendや入力writeを成功へ補完しない
- 理由・代替案: ACSの情報欠落例外は実測範囲のみ。Source getterにsetterが有るだけではhost能力を証明しない。失敗時の保守的なcompletion flagも実副作用発生の証拠として使わない
- 影響: research F23/F24と各receipt。researchは進行中のままlocal checkpointへ保存し、取消・寿命・型/LOBの残る調査へ続ける

## D12: 取消は自分のdatabase jobを有界に待たせる経路で調べる

- 背景: input LOBの2fresh write/分割前提は得られたが、別control接続によるcancel/active SQL/会話再利用は未観測。actual ConnectionImpl.cancelとStatement.cancelをrootが再度開いた。IBM SupportのQSYS2.QCMDEXCとDLYJOBの公式説明は、CL実行とcurrent jobの秒単位delayを確認できる
- 決定: Sourceの新規専有database会話で、定数QSYS/DLYJOBをQSYS2.QCMDEXCから短く実行できるか確認し、可の場合のみ有界delay中に同connection対象cancelを試す。shared表/他job/装置やWindows desktopへ操作を広げない
- 理由・代替案: 大きなqueryで負荷を作る代わりに、既知の秒数だけown jobを待たせる。request flushと処理完了を区別し、cancel API returnをactive query中断やremote job終了ackへ補完しない。非割込みのCLである可能性は未確認のまま観測する
- 影響: research進行中の安全観測。socket/read/process/worker待ちを有界にし、通常完了/SQL拒否/取消応答/後続可否を別々に記録する。native cancel設計や成功はまだ未承認

## D13: 取消応答・cell異常・会話再利用を独立した観測として扱う

- 背景: own-job delay2freshはcancel method return後も通常完了し、早期中断を証明しなかった。演算異常query2freshは例外無しでmapping-error NULL/警告と正常行を併存させた
- 決定: nativeの取消応答と業務完了、正常NULLとmapping error、部分行と警告を別状態として設計に渡す。SourceのAPI return/exception有無だけで成功・中断・全cell正常と判定しない
- 理由・代替案: 過去の推測を実機と原典で覆した。純SQL/lock待ちの中断やlogged table rollback等は依然未確認で、共有資産へ推測で操作を拡げない
- 影響: research F26/F27。新nativeのtyped outcome/資源/診断の責務はdesignで定め、実装前に未確認と対応matrixを明示する

## D14: scale付き整数も元のunscaled値を保持する

- 背景: actual SQLInteger scale2のraw12345はBigDecimal123.45へなる一方、raw re-encodeが123へ変わることを2freshで確認した。63桁decimal/12桁timestamp/4文字codec系統等の正常fixtureも一致した
- 決定: SQL field lengthだけでProgramの整数値へ落とさず、metadata scaleとunscaled値を保持する設計へ渡す。Sourceの再encodeで情報を落とす動作は取り込まない
- 理由・代替案: ACS情報欠落の例外は測定した事実に限定する。実ホストで当該scaled整数型が返る条件や不正Boolean全域を測定済みに拡張しない
- 影響: research F29/source-scalar-initial.json。value ownerとstrict codecの再利用範囲、未対応型/日時精度の明示をdesignで確定する

## D15: 資源の寿命はinput/outputとrow/result/statementを分ける

- 背景: 2fresh実機でoutput値は次row/EOF後も元の値を保った一方、result close後に拒否された。input値はresult close後の直接write/readが通りstatement close後に拒否された。Source.freeは既失効時の負RCを隠す
- 決定: 行進行・EOF・result close・statement close・明示freeを一つのclosedフラグへ落とさない。所有/世代/予算とreplyを追える設計へ渡し、Sourceの正常returnだけでcleanup完了としない
- 理由・代替案: 寿命を短く推測して正当なLOBを使えなくすることも、失効したhandleを別資産へ再利用することも避ける。測ったdefault条件と他hold/transaction条件の未確認を区別する
- 影響: research F30/F31/F33。内部点検F25〜F32はCHECK ok/FINDINGS0（一次事実の確認/正式reviewではない）。具体的なnative owner/対応matrixはdesignで対抗レビューする

## D16: 原典調査を設計へ渡し、未確認の実効果を保証へ混ぜない

- 背景: F1〜F37とpure/実機2fresh・direct別経路で主要な設計入力が揃った。直接requestのRPB create/cursor close/delete ackとSQLCA取得も成功した。F37 receiptのscopeはhelper実体に合わせstatementのみへ訂正した
- 決定: researchを完了しdesignへ進む。native SQL実装成功、logged表rollback、pure SQL中断、複数result/output marker、全host版/型/圧縮、mixed CLOB任意位置writeは未確認のまま明示する。Sourceのfree正常returnや取消API returnを効果の証拠へしない
- 理由・代替案: 安全な専有資産の範囲を超えて共有table/他job/実libraryを推測して調査を延長しない。未対応を明示する新規API、所有loopbackと後続native安全liveで検証可能な構造を設計する
- 影響: 研究receiptはJava/ACSを通常testへ持ち込まない。製品コード未変更、programのWindows GUI保留も維持。designはユーザー指示のサブエージェント対抗レビューとformal doccheckを通す

## D17: 接続ownerと世代付き資源台帳を採り、値の共有は最小の数値核へ限定する

- 選択肢: statementが接続を消費する直列型、常駐actor、Databaseが接続を所有し封印tokenで資源を指定する台帳
- 決定: 第3案。複数statement/result/input/output LOBを同一会話へ結び、ネットワーク操作は常にDatabaseの排他的borrowで直列化する。token Dropで暗黙のasync cleanupをしない。台帳がownerで、明示closeと会話closeで回収する
- 理由: 接続消費型では複数result/LOB操作が過剰に制限され、actorはpure/任意clientの境界と取消の理解を複雑にする。封印token/世代/容量/明示cleanupなら通常owned loopbackで寿命を反証できる
- 共有: Decimalとpacked/zonedの厳密数値核だけをhostserver::numericへ移し、Program/SQLから直参照する。Program Value/ProgramLimitsのSQL流用・再輸出aliasは置かない
- 承認: full×autonomous/humanGates無し。方針を先に記録し、成果物と共にCLI design approveで受ける。人間の承認済みとは記録しない

## D18: 取消は明示control接続と操作世代に限定し、曖昧な遅延取消後の再利用を禁止する

- 選択肢: 共有接続への割込みwrite、資格情報を保持した自動control再接続、caller提供の認証済み専用control
- 決定: 第3案。targetと同じClient準備context由来・同peer/Database serviceのcontrolだけを消費し、target job IDは封印ticket内でのみ保有する。操作開始/取消lease/終了を同じ小さな同期gateで調停する。wire write/await中にmutexを保持しない
- 理由: 旧操作のticketが次操作を取り消すraceを防ぐ。controlの送信後timeout/dropはtargetを再利用禁止にし、sourceのAPI returnを中断完了へしない。再認証/再実行/別接続cleanupはしない
- 影響: 共通Client/Connectionにcrate-private準備context identityが必要。cloneした同Clientは同context、別prepareは別context。これは認証/認可の代替ではなく誤送信の局所防止。詳細/状態をdesign/architectureで固定する

## D19: design対抗点検R1でLOCの受渡しと未対応statement kindを閉じる

- 指摘: must2件。LOCのpublic result/bindingからread/writeへ渡す型経路が欠落し、Set/Connectionの実行契約が不明だった。CLI doccheck report design --findings 2を修正前に記録した
- 対応: ResultCellのOutputLobTokenとBindingのInputLobTokenを追加し、pure内部LOCから台帳へのhandoff/課金/型・親一致を明示。Set/Connectionはprepare以前のUnsupported/NotSentとし、typed設定APIだけを対応する
- 根拠/影響: design「pure値・結果」。原典と実機の照合ではなく、文書内の実装経路/対応matrixの閉じ方の修正。人間レビューの完了へ数えない

## D20: mode2を明示要求する既定方針のSource read-only入力を追加確認する

- 背景/根拠: design openのmode2方針に対し、F38/verification/source-true-autocommit.jsonを研究承認後の補足として追加した。actual property名とmode選択はrootが直読し、新規Source2freshでmode2/getAutoCommit/定数行/EOF/local closeを確認した
- 決定: nativeも明示mode2を要求し、拒否時は自動mode1 fallbackしない。Source read-only確認をnative/transaction復元へ拡張しない
- 影響: 最初のSource transaction fixtureはdefault mode1であり、そのrollback後2rowの事実を変更しない。designのnative mode2未確認という記述も正しいまま保持する

## D21: design点検R2の残る2件を限定修正し、構造工程へ申し送る

- 指摘/記録: CLI report design --findings 2を修正前に記録。Set/Connection拒否のR1置換は末尾句点の不一致で実ファイルに入っていなかった。rootが現物を読み直して一致assertion付きで適用した。R1で対応済みとしたD19の当該記述は、この修正時点で初めて成立する
- 追加指摘: 出力marker LOCは行resultを持たない場合があり、row出力LOCと同じ親にできない。未測定寿命を推測で追加せず、本workでは出力marker LOCを明示Unsupportedとした。事前describeならNotSent、実行後判明ならpartial結果/診断を残しClosed/remote Unknown、推測cleanupしない
- 上限: formal design doccheckは2/2で終了。修正文をrootが照合したが独立R3/0件とは記録しない。残る型/予算/取消の疑問はarchitectureと最終reviewで判断する
- architecture採否: 共有numeric抽出/Connection handoffという境界移動、新台帳/取消gate、複雑な型/状態の3条件に該当するため自律的に実施する（protocol4.5）。human approvalは要求しない

## D22: 構造はpure codec・session台帳・取消gateの三境界へ分ける

- 選択肢: Databaseの単一巨大module、各tokenが独立I/O owner、pure/parserとclient/session/資源/取消を分割
- 決定: 第3案。台帳とsocketはsessionに一つ、保持ledgerは返却値にもleaseを渡す。pure予算/数値はclientを参照しない。取消gateは短い同期lock＋RAII leaseだけでsocketを所有しない
- 理由: 分割後も台帳・予算・取消の協調を単一ownerで反証でき、async Dropや暗黙接続を避けられる。public deadline包装は既存private Deadlineを内部へ委譲し、別のtimeout機構を作らない
- 承認: autonomousの方針記録。architecture文書と共にCLI approveで判断する

## D23: architecture点検R1でfuture破棄時のepoch終端を明示する

- 指摘: must1件。socketのDropは定義されていたが、未poll/Active破棄でgateをSettledにするownerが欠け、古ticketのActive照合が残る可能性があった。report architecture --findings 1を修正前に記録
- 対応: 一意なOperationEpochGuardをPendingからrunへ移し、全return/drop/errorで冪等settleする。Active時はSettled公開後Exchangeをdrop。既存cancel lease併存を維持し、control実write直前にもActive/epochを同lockで再確認する
- 影響: architecture C7。将来のowned loopbackは未poll/Active/lease併存の各Dropと、drop後ticketの無送信を反証する

## D24: 大規模なSQL consumerを6つの共同検証sliceへ分ける

- 判定: codec/metadata/資源/取消/外部probeは共通の新native値・予算・台帳へ高結合で、単独の製品機能としてdeliverできない。一方、producer契約の通常回帰を固定してconsumerへ渡すseamは明確で、漸進reviewの価値が大きいためsubtaskを採る
- 方針: 01 scalar-contracts → 02 wire-formats → 03 statement-client → 04 lob-stream → 05 transaction-cancel → 06 verification-assets。詳細taskは各子tasksでscope内だけ分解する。子の通常回帰と親の統合/live/GUIを区別する
- refactorの扱い: numeric抽出だけを独立subtaskにしない。01の先頭の順序付きコミットとして行い、同sliceの新しいSQL値consumerと共同で確認する。SQLのvalue contractが共有核のseamを定めるため、単独の先行work/PRを増やさない。親review補助には共有核の移動と後続利用を示す
- 承認: autonomous/humanGates無し。方針記録後、formal tasks doccheck/coverageとCLI approveを行う。途中push/PRはしない

## D25: scalar子01の正式reviewを完了し、wire子02へ進む

- 根拠: child01の6taskを個別local commitし、cross指摘0・正式両OSpackage default361/client508/同52成果物Node無し508・doc19・既存5smokeを確認した。Source facts追加はF39〜F44にあり、native SQL成功と区別した。正式review must/should/nit全0でCLI cursorが02へ自動前進した
- 決定: 親T1だけを完了とし、02-wire-formatsのscope内tasksへ進む。Native numeric/error/limits/value/temporal/cellとraw/containerを所有元から使い、旧Nodeのwire/設定/API互換を作らない
- 留保: SQL wire/client/LOB/transaction/cancel/新probe、親統合/実機/全workspace最終回帰/Windows GUIは未完了。既存program親D18のcurrent snapshot再確認とGUI留保も維持し、SQL子の合格へ読み替えない
- 影響: child01のtest-result/walkthroughが02への契約・未検証の引継ぎ。formal記録をlocal commit/clean後に次子を開始し、途中push/PRをしない

## D26: 02着手前にSQL templateの単位を原典へ戻す

- 背景/証拠: architecture C3の「40byte template」はF2の「共通20＋template20」と不一致。rootのactual initialize/parse直読とSource2freshの独立request write/reply synthetic getter（F45）で、template20/CP開始40を再確認した
- 決定: C3の誤表現を取消線で残し、共通20＋SQL20へ訂正する。新規wire codecが共通headerへ40を追加する案を採らない。reply+30のgetter名をresult count/host echoへ推測しない
- 影響: wire child02のtasks/fixtureへ正確な単位を渡す。owner/台帳/取消構造や子scopeは変えず、過去のarchitecture独立R2を今回の訂正確認済みと遡及しない。子実装/正式reviewで実byte oracleを確認する

## D27. 一時表の状態不明とWindowsの操作条件を未解決として保持する

Linuxの一時表作成は確認を得られず、停止時点の状態を保持する。別会話での削除や同条件の再試行には進まない。別の会話での独立した読み取り・LOB・取消の実機結果はそれぞれ実証済みの範囲で記録する。取消のWindows側は、port mapperの未応答と、サービス用ポートを明示した2回の成功を別に扱う。

WindowsのSCS操作は自動化がクリック前に中止した。通常デスクトップとTauriの起動・終了を確認したため、アプリの起動結果を保持する。OS操作の合格や一時表の完了を推定せず、aidevの親統合を開いたまま、独立して進められる移行全体T7に着手する。

## D28. Sourceのmode1とRustのmode2で一時表の観測条件を区別する

SourceのDatabaseTransactionFactsは既定mode1でsetIsolationとautocommit無効を適用する。RustはTransactionで初期autocommit無効でもmode2を使う。F21でrollback後に2行を観測した事実は保持し、Rustで同じ行数を必須にする仮定を撤回する。Rustの承認済みcommit後1行と同会話insert後2行を確認し、rollback後はこの条件から取り得る1行または2行を観測する。次のinsertとautocommit切替時の確認は観測した件数を起点にする。

初回のDECLARE実行応答の原因と実機の一時表の状態は未確認のまま保持する。同条件の再実行や別会話での削除は行わず、子06の合成対向で応答が未分類の経路の無再送と閉鎖を確認する。
