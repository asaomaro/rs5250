# 決定記録

## D1: 親T4を独立full×autonomousとしてrequirementsから進める
- 背景: 親T3/native-hostserver-clientは339ba7eでformal test/review/local deliver済み、task別履歴を保持してclean確認した。次の先頭未完了は親T4で、現物にprogram/command/PCML moduleは無い
- 決定: native-hostserver-programをfull×autonomousで作成し、requirements→research→design→必要architecture→tasks→coding→test→review→local deliverを進める。技術・原典/実機で解けることを利用者へ質問して止めない
- 理由 / 代替案: 既存接続の成功は業務呼出しの完成でない。値/ABI/外部記述/副作用/所有が跨がりlight条件を満たさない。charterは存在せず、新規work/branch作成の追加確認は持続する自律指示により省く。既存feature branchを継続する
- 影響: 依存はclient/base/ebcdicのdeliver済みwork。PCML/圧縮/DSL/ABI/実機専用資産は調査前に実装方式を固定しない。rootが原典/実機/Cargo/OS/工程/commitを所有し、内部Rust/文書点検だけを委譲可。途中push無し、確認事項が必要な時か全体完了まで継続する

## D2: 旧GUI保留の現行事実を親台帳へ同期する
- 背景: 親tasksのリスク欄が当時のWindows GUI保留を現行のまま残していた。display-inputは6c911e4でtrusted-inputを含めdeliver済みであり、H1 T7でもWindows launcher5は成功した
- 決定: 親の古い保留記述を取り消し線で残し、解消したwork/commitへの参照へ更新する。過去researchのScreen-saver観測とその失敗を消さない
- 理由 / 代替案: 現行taskを過去の環境状態で阻害せず、H1 launcherとSCS trusted-inputの観測母集団も混ぜない
- 影響: 新規programの要件/実装範囲は不変。親T4のチェックは当workの正式deliver後だけ行う

## D3: 機能索引で判明したcommand定義/構築とmessage受信を要件へ明示する
- 背景: researchでrootが旧command packageの公開export索引を確認し、command-template/build/run（定義取得/型に基づく構築/cache）とmessage-receive（選択/待ち/既読/除去）が単なる返信診断とは別機能であると判明した。ACS実RemoteCommandImplRemoteにもQCDRCMDI呼出しがあることをroot直読した
- 決定: 親T4のcommand/メッセージの機能範囲として要件へ明示し、Source/原典で詳細と副作用をresearchする。旧NodeのAPI/値/Config表現は継承しない
- 理由 / 代替案: 返信メッセージのdecodeだけでmessage受信を実装済みとせず、command定義/安全構築を置き去りにしない。受信の除去/既読化は副作用であり、名前からreadonlyと推測しない
- 影響: requirementsへ差し戻しR2で内部点検する。7ACのIDと目的は不変、AC1/AC2の対象を具体化。native codingはまだ開始しない。PCML/command定義を別socket serviceにしない


## D4: message受信の誤ったAPI分類を原典で訂正する
- 背景: requirements R2の「program message受信」はrootが機能名から分類を取り違えた。旧索引message-receiveの実対象はQMHRCVM。実ACS MessageQueue.receiveもQMHRCVM、IBM公式はこれを非program message queueと定義し、QMHRCVPMとは明確に区別する（research F15）。過去の用語を根拠に別APIを追加しない
- 決定: ~~program message受信を対象とする~~ → 非program message queue受信（QMHRCVM）へ用語を訂正する。元の選択/待ち/既読/除去の機能と7ACは維持する。program callの返信診断とqueue受信は別物のまま
- 点検上限: requirements doccheckはR1/R2を消化済み。訂正後の3回目はCLI上限に従って実施せず、同工程のゼロ指摘を再計上しない。訂正差分とresearch F15の対応はdesignの独立内部点検と正式reviewへ申し送る（protocol-check上限時fallback）
- 影響: QMHRCVPMを要求範囲へ増やさない。原典読取・公式調査の既読分は両APIを混同しないための証拠。製品コードは未着手


## D5: queue REMOVE後のkey一致を誤った試験前提として破棄する
- 背景: own QTEMP liveのSource高位REMOVEは正常に本文を返しqueueを空にするが、keyが受信前と異なる。3つのpayload長・2fresh接続で再観測した（research L4/L5）。keyの値/意味は記録/推測しない
- 決定: ~~REMOVE後のkeyは受信前と一致すべき~~という試験条件を撤回する。除去後keyの無効、返却本文とqueue状態、cleanupの成立を検証する。FIRSTはSource高位receiveでは未許可なのでdirect program API経路で測る
- 影響: 先行失敗receiptは残す。Source失敗をnative成功として扱わず、後続nativeの結果型でkeyの有効性と生データ保存を区別する


## D6: 事実に基づくpure program ownerと任意client consumerを採る
- 背景: researchは51a7689で承認/local commit済み。ACS Source・安全liveとnativeの合格を分離した。複数consumerと値/記述/所有/期限が跨がる
- 決定: pure program codec/値/XMLと任意client::CommandClient、共通通常program callを使う。Connectionの認証VRMを保持し通常counterで属性を交換する。XMLは既存lockのquick-xml0.42.0/default empty、外部resource無し。構造はarchitectureで確定する
- 代替案: generic public raw socketは所有/相関の誤用入口となる。consumerごとのsocket/認証複製はH1の保証を分断する。正規表現XMLはgrammar/参照/量の検査を持てない。Java/Node helperは製品依存にせずresearch scratchだけとする
- 影響: design R1独立内部点検は0。rootが追加でterminal frame/複数recordとPCMLゼロ容量outputの境界を明記しR2で再点検する。原典との照合はrootの責務、委譲は内部一貫性だけ

## D7: 新規nativeの未対応を明示し、情報の黙示損失を避ける
- 背景: ACS raw decimal63桁/PCML31桁、literal count0/ref0、length0の補完、NaNの正規化が数値観測で判明した（research F20/N6/N7）。旧TS機能索引の型数はPCML全体の定義ではない
- 決定: exact decimalをdigit列で扱い、float bitsとraw replyを保持する。NaN payload保持はACSが情報を正規化したことを2fresh JVMで観測した根拠に基づく。PCML初期対応を1..4と7型へ明示し、それ以外/bidi/on-thread/length0補完/output容量0等は通信前Unsupportedとする
- 代替案: JS double/旧Node値wrapper、余分なscaleの丸め、未対応attributeの無視、length0を別解釈で実行する案は採らない。全ACS PCML機能を当workで無条件対応したとは主張しない
- 影響: pure raw bytesの呼出し入口は残るが自動fallbackはしない。未知metadataとrawは明示borrow、Debug/error/Serializeへ本文を出さない。所有bufferの消去とparser内部/caller/OSコピーの保証限界を公開する


## D8: composite操作全体をReadyCommand guardで所有する
- 背景: H1のExchangeは一往復の取消を閉じるが、定義取得の2往復間やPCML値decodeまで含めたpublic操作全体は別に所有する必要がある。H1 ClientErrorはClosed固定であり、通信前の入力エラーへ流用できない
- 決定: ReadyCommandをtakeするOperationGuardを設け、全内部呼出し/最終期限検査後だけ返す。Input(ProgramError)/Conversation(ClientError)を分け、PreparedRequestをlease前に完全予約・相関bindだけをH1factoryで行う
- 代替案: FramedConnectionのfactoryを一般化する案、全preflight errorをClosedとする案、各Exchange後にpublic clientへ先に返す案は採らない。既存ReplyReceivedを保持しCompletedHostの意味は結果metadataへ限定する
- 影響: architecture R1独立内部点検0。後続consumerはguard/deadlineを複製せず共有し、cross/正式reviewで取消・raw/typed・cacheを再確認する


## D9: 大規模で共同検証が必要な変更を5 subtaskへ分ける
- 背景: tasksの3層決定木/protocol-subtaskを読み、値/codec、所有client、複数consumer、PCML、検証入口のproducer→consumer境界がある一方、親T4の完了は共通guardと全consumerの結合検証を要すると判断した
- 決定: 01-pure-program→02-command-client→03-command-consumers→04-pcml→05-verification-assetsのscopeを親tasksで凍結し、子はtasks/coding/test/reviewのみ行う。親は統合test/review/local deliverを所有する
- 代替案: 全体を一つのcoding/reviewへ詰める案は変更量が大きく漸進reviewの価値を失う。独立workへrequirements/designを複製する案は共有plan/guard契約を分断する。子の再分割はしない
- 影響: 各子の依存は前の子review。taskごとの検証/独立点検/local commitは従来どおり。子完了後も止まらず次の子へ進み、親T4/移行全体へ継続する。途中push/PR無し

## D10: 子codingの原典/実測で属性RC一律拒否を撤回する
- 証拠: 子01 D13/verification/t5-attribute-warning-live-source.json。実ACSのown接続を2経路×2freshで測り、属性RC260/262でも同一接続のread-only commandが成功した。rootは実processReturnCode全switchも開き直した
- 訂正: ~~属性RC!=0はすべてhost拒否~~を破棄し、0/256/260/261/262/263/264を成功/警告として扱いrawを保持する。未知RCを継続成功へ補完しない。親designを取り消し線と子D13参照で同期した
- 影響: requirementsの範囲は変えず、後続CommandClientはこの属性分類を使う。command/programの業務成功を警告の分類で上書きしない。実機未再現のwarningや短い拒否形は未確認として子の記録へ辿る

## D11: 子02のreview承認と子03へのhandoff
- 証拠: 02-command-clientのT1..T5各local commit、cross0、正式testの両OS package/client185と同一Node無し、公開文書型検査、正式Linux起動2本、root5観点＋独立正式R1の0指摘。CLI review承認で子03へcursorが進んだ
- 決定: 親tasks T2だけを完了へ同期し、子03は同じOperationGuard/絶対期限/予算/raw keeper/接続dispositionを消費する。C6/C7の定義/CL/queueは未実装なので次のtasksへ進む
- 限界: 本親の全AC/安全live/全workspace・Windows launcher/最終handoffと外側hostserver T4は未完了。mac/Windows OS-origin stall未確認を維持し、子合格で埋めない。途中push/PRなし、子deliverなし

## D12: CMDD0100の無副作用という含意を撤回する
- 証拠: 子03 D8/verification/source-definition-schema-t2.json。rootが標準4commandの実ACS getXML（refreshXML(true)→CMDD0100）とdirect CMDD0100を2fresh接続で比較し全一致、ChoicePgmText/ChoicePgmValuesを返す実例を確認した。IBM公式QCDRCMDD Usage NotesもCHOICE(*PGM)ならAPIが選択肢programを呼ぶと記している
- 訂正: ~~CMDD0200を避ければCHOICEPGM呼出しを避けられる~~というdesignの含意を撤回する。nativeの追加要求/IFS出力/拡張format禁止は維持し、server API自身の呼出し可能性と取消時完了不明を公開契約へ明記する。実際のCHOICE呼出し回数/副作用を実測したという主張はしない
- 影響: 対応API/2往復/guard/予算/scopeは変えない。取得は明示操作であり、勝手なbackground preloadや再送を増やさない。新しいuser判断は必要なく、原典/実測を過去の含意より優先して子03 T2/T5/公開文書へ引き継ぐ

## D13: 子03をreview承認しPCMLへhandoffする
- 証拠: 03-command-consumersのT1..T9各local commit、全task独立点検、cross R1/R2の0件、正式test R2の同一source採用と両OS pure179/client275/同30 Node無し275、実Rust例2本の両OS外部Cargo check、新workspace/SCS buildと専用Linux起動2本。正式review R1should1はDecimal保持容量のT9で修正し、R2は新規0件/未解決0。CLIは通算must0/should1/nit0で承認し子04へcursorを進めた
- 決定: 親tasks T3だけを完了へ同期する。子04は既存bounded XML/値/strict codec/通常program・service planと同じguard/期限/累積Budgetを使い、parser/値/接続を複製しない。元入力の応答待機前解放と移譲ownerのcapacity課金を引き継ぐ。新規nativeユーザー向けで旧Node/JS/設定互換は作らない
- 限界: PCML/新probe、親の全workspace/Windows launcher/安全native live Source・Linux・Windows各2反復、後続QGY/SQL workflow/spoolと外側hostserver T4は未完了。Sourceの実定義/CL/QTEMP観測をnative業務実行や製品完成へしない。macOS/実機TLS/OS IME等の未確認を維持。途中push/PRなし、子deliverなし

## D14: 親実機R1の誤った成功targetを子05へ差し戻す
- 背景: 子05正式R1後のLinux readonlyは、通常program/PCML/serviceと定義取得まで成功したが、CHKOBJの実定義に含む未知Depを意図通り拒否し、typed CLの送信前で停止した。原文コマンド/完全metadata receiptを親test-resultへ残してからtest sent_back、子05のreview/test/coding承認を取り消した
- 決定: 子05 T7/D19〜D21で通常CHKOBJ成功を維持し、typed取得/構築/送信はRTVJOBAの既知CPD0031拒否controlへ訂正した。一般builderの未知条件を無視しない。親AC2の実行/結果/host拒否/closeを検証し、typed CL業務成功は未確認と明示する
- 理由・代替案: 実ACS getXML/direct CMDD0100→native pure build2fresh、Source CommandCall/QCMDEXC×2fresh、および修正後native Linux/Windows各2freshの11step/RC1024/Ready/cached/同job/getter/closeが整合した。子7taskの各local commit、cross R2と正式test/review R2を再通過し、39287e0で親T5へ戻した。過去R1記録は歴史として残す
- 影響: 親統合test R2を開始する。既存Sourceの単純metadata parse/buildや合成peerの成功を、未確認のtyped CL業務成功へ補完しない。core/PCML/未知Depの対応範囲は変えない

## D15: 親R2のSourceとnativeの安全liveを別経路で確認する
- 背景: rootがactual ACS Command.refreshXML(true)、MessageQueue.send/receiveと既存QMHRCVM明示conversionの原典/観測を開き直し、vendor非同梱のscratch helperを用意した。Source helperは同jobの有効なJOBI0100 headerを検査し、own QTEMP作成確認/post job/接続/直前jobの全gate後だけ削除する。作成/同job未確認や失敗を成功へ補完しない
- 決定: Source full readonly/own-QTEMPは各2fresh。高位program/service/PCML/direct ABI、basic definition/direct API、既知RTVJOBA拒否、queue本文3/10/40・Same/Old/First/Remove/empty/wait/所有削除/不在/local closeが全成功した。nativeはLinux/Windowsのreadonly/queue各2fresh、queue32step/作成確認/同job/削除不在/remote_unknown=false/closeを確認した。readonlyは同sourceの子05T7実機証拠を採用し、不必要に再実行しない
- 理由・代替案: Source高位getTextと明示conversion65535のdirect DataをRAMで比較し、nativeはDataだけを比較する。send keyをreceive keyに転用せず、Remove返却keyは無効として無視する。fresh間/Sourceとnative間でjob/getter実値の一致を要求せず、実値・raw・host識別子・digestを保存しない。verification/integration-live.jsonは閉じた結果と数値/booleanだけで、子停止/local closeをremote job終了ackにしない
- 影響: 実機TLS、OS送信stall、typed CL業務成功/macOS/IME/clipboard/実印刷/長時間は未確認のまま。最初の集計器はWindows queue専用receiptのfile名を元のcombined名で読もうとして失敗したため、実在する専用receiptへ訂正し、全runとcleanupを検査してから記録した。失敗実行や追加反復の捏造をしない。次に全workspace/必要examples/Node無し/Windows GUIを確かめる

## D16: Windows GUIの環境保留を通常試験の成功で埋めない
- 背景: 親R2のWindows GUI preflightはinput desktopがScreen-saver。以前の「自動解除を試して、難しければ他の作業」の指示に従い、scopedな1pixel入力を試した。通常threadはSendInput0、同threadのdesktop割当ては170、専用no-window threadは既存read/write権で割当て成功したがSendInput0/5で、input desktopは変わらなかった
- 決定: 自動解除はできていない。Windowsへ解除/必要ならunlockを非同期依頼し、通常build/test/cold build等を続ける。設定/ACLやロックpolicyを変更せず、Windows資格情報を入力せず、screen saver processのglobal killをしない。観測のexact原因がlock/UIPI等のどれかは未確認とする
- 理由・代替案: [Microsoft SetThreadDesktop](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setthreaddesktop)は既存window/hookを持つthreadでの失敗条件を明記する。専用threadで呼出し条件を分離しても実入力は拒否された。verification/windows-desktop-unavailable.jsonは環境観測であり製品失敗/GUI合格の証拠ではない
- 影響: 親test/review/deliverと外側T4は未完了のまま保持する。条件待ちが続く場合、外側tasksの「条件不足は未確認のまま、着手可能な独立taskを先へ」と利用者の指示に従い、T3にのみ依存するT5 databaseの要件/調査を進められる。T4依存のworkflow/listsを先へ完成扱いしない。解除後は追加確認なしで保留GUIへ戻る

## D17: GUI以外の統合証拠をcheckpointし、独立依存のtaskへ進める
- 背景: Windows input desktopは依頼後の再確認でもScreen-saverのまま。親T4に依存しない外側T5 databaseは、deliver済みT3 clientだけを依存に持つ。外側tasksは条件待ちの独立task先行を明示許可する
- 決定: Source full2scenario各2freshとnative両OS各2scenario2fresh、Linux workspace743/890・Windows742/889、同90成果物Node無し890/889、hostserver pure305/305、両OS Node無しPATH/新target client例cold buildと親最終Linux smoke5を記録する。構成差/反復/partial scopeを合算せず、Windows GUIは未確認のままtest/review/deliverを承認しない
- 理由・代替案: verification/integration-{live,linux-workspace,windows-workspace}.jsonと生smoke、最終source477file一致が根拠。macOS/実機TLS/OS stall/typed CL業務成功/IME/印刷等の留保は維持する。待ち時間を根拠に解除や承認を推測しない
- 影響: 現在の検証証拠をlocal checkpoint commitしclean確認後、着手可能なT5 databaseのfull×autonomous requirements/researchへ直列に進める。解除通知または実際の通常desktopを確認したら追加許可なしで親GUIを再開する。外側T4の完了チェックと親deliverは保留し、途中pushは行わない

- D17の内部整合点検: read-only別contextで件数/反復/cold scope、Source/nativeの境界、R1失敗原文、GUI未承認/外側T4未完了、独立T5依存を照合し不整合なし。正式reviewを代替しない

## D18: 後続SQLの数値owner変更後は過去の477file一致を現在の合格へ使わない

- 背景: 後続`20261117-native-hostserver-database/01-scalar-contracts`のT1がDecimal/packed-zonedを共有numericへ移し、Program/CL/PCMLの参照とadapterも変更する。D17/親R2の477file snapshotとは異なる
- 決定: D15〜D17と各verificationは当時の観測として保持し、現在コードの正式親統合合格へ補完しない。SQL T1のpackage両OS通常検証はSQL子に記録し、当親の全workspace/最終成果物/live/GUIとは分ける
- 影響: GUI再開/親test承認前に現在snapshotを固定し、変化の影響に応じて通常/起動/必要安全liveを再確認する。外側T4と親test/review/deliverは引続き未完了。数値所有移動をNode互換/設定移行コードで埋めない

## D19: 現行の起動と安全実機で親統合を再開する

- D16・D17のWindows保留は当時の結果として保持する。現行の必須条件はdesign「検証」とtasksのWindows launcherで、`verification/integration-r3.json` のネイティブ5ケースを採用する。SCSの前面ウィンドウでの失敗は保持し、物理デスクトップの帳票表示と操作は移行T5へ引き継ぐ。Linuxでは既存のSCSを含む起動確認を取り直した。
- D18に従い、共有数値ownerの変更後の現在のソースで通常回帰と起動を確認し、実機の読み取り専用経路を両OSで各2回取り直した。Sourceの実機比較と同一ジョブで削除・不存在を確認済みの専用QTEMPは当時の証拠として使用する。型付きCLは既知拒否と再利用までを確認した。
