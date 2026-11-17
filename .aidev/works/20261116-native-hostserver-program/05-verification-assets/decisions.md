# 決定記録

## D1: 全consumerの検証probeは閉じたscenarioで提供する
- 背景: 親tasks T5は新規hostserver_program_probeとblackbox/横断失敗/公開手順を凍結している。既存の低位APIは任意program/commandを扱えるが、検証で任意の業務を実行する必要はない
- 決定: readonly（現在job/標準getter/標準定義/存在検査）と明示own-QTEMP queueのscenarioを分け、全consumerを既存CommandClientから通す。自由なcommand/target/旧JS値/任意XMLの診断口を増やさない。比較はRAM内だけ、receiptは固定分類/数値/boolに閉じる
- 理由 / 代替案: 任意操作DSLを先に作る案は検証より広い公開契約と認可/秘密表面を作る。旧形式JSON wrapperも新規native製品の方針に反する。低位Rust APIの能力は既に子01〜04で提供し、上位HTTP/MCP/UIは後続で個別に設計する
- 影響: 子tasksは6直列に分解し再分割しない。共通化は既存native例の有界admission/stdioだけで、認証/bootstrap/wire ownerは既存libraryを使う。実機/Source/Cargo/OS/変異/工程はroot所有を継続する

## D2: 子05の通常検証と親の結合検証を分ける
- 決定: 子05はcompiled helper/blackbox/合成childと公開手順を単独で検証する。安全live、Source/Linux/Windowsの別経路2fresh反復、全workspace/Windows launcher/GUIは親統合testで実行する。各子test-resultの未検証の穴を親確認表へ渡し、通常成功で実機の空欄を埋めない
- 安全条件: queueはQTEMPだけで事前不在と作成成功を条件に削除し、破損/取消時はremote完了不明を保持する。実資格情報/識別子/payload/digestを追跡せず、通常CargoはNode/Java/ACS/liveを使わない。明示local secret入力は実行プロセス内だけで受け、内容をagentの出力へ出さない

## D3: 共通failure最大予約は後続command phaseも含む
- 背景: T1共通化後、rootはmaximum_failureのphaseがauthenticateに固定されていることを実読した。既存H1 probeの範囲より、共有helperのphase_nameは既にcommand_attributesも返せる。rootが全14Kind/16Phase/3Deliveryの現在集合を数値上限host RCで組み合わせる独立oracleを追加すると、exact1の行動失敗になった
- 決定: 最大failure receiptは最長の現在labelであるcommand_attributesを使う。通常出力は変えず、I/O前の保守的な予約を共有consumerへ広げる。new probeで足りなくなってから送信後にlocal output failureを返す案は採らない
- 影響: commentはこのD3を参照する。共通化は既存native検証の責務だけで、library/auth/transportや旧Node互換を追加しない。root発見を独立taskcheckの件数へ混ぜず、補正前redと復元後のOS検証を別に記録する。T1の現在アンカー内の調査なので追加探索0

## D4: T1の抽出はnative例支援に閉じ、compiled mainも毎回検証する
- 決定: Configurationのclosed field/ports/CA/timeouts、strict unsigned/Sensitive/UTF16とowned credential admission、stdio/Count/encode/reserve、固定client failure分類をexamples/support/mod.rsへ移す。operation/request schema/runtime/evaluateは元probeに残し、pub(super)以外の公開API/認証/bootstrap/transportを追加しない。旧Node互換の維持ではなく既存native境界の共有である
- 検証方針: author3unit＋rootの全failure最大1unit/escaped duplicateとfloat UTF16の2blackboxが新規6関数。既存probe6blackbox/3unitも維持する。floating値は65/85へ変換すればvalid ASCIIとなり、不正surrogate/NULの別拒否へ隠れない。escaped keyはdecode後の同じmemberとして拒否し、先行attributesのloopback接続も起こさない
- 反証: 11種類はsemantic重複、float coercion、stdin lookahead、serializer上限、encode後alloc、reserve上限、flush、plaintext trust roots、timeout上限、Sensitive上限、旧最大phaseを個別に壊し全てexact1行動失敗で検出した。blackboxは別mainをspawnするため変異ごとにstandalone exampleをbuildし、古い成果物を使わない。最後に原文SHA256の一致を確認して復元し、最終両OSを再検証する
- 限界: 消去試験は所有したinitialized live領域の安全な検査で、旧allocationの解放後読取り/新unsafe observerを追加しない。caller/serde/依存/allocator/OS/register全copyの消去保証ではない。最初のroot helperはformat文字列のbrace1箇所でcompile拒否になり修正したが、製品不具合/行動反証へ数えない。usual testのNode/Java/ACS/live依存を増やさず、commit前の秘密検査も以後uvの明示env-file＋Python標準libraryで実施する
- 影響: taskcheck R1は0件。root/authorの追加探索はいずれも0。strict/明示stage/秘密検査/local commit/clean確認後にT2へ進み、本taskで後続scenarioの実機成功を主張しない

## D5: readonly probeの新native requestと原典数値を固定する
- 決定: version1/config（共有Configuration）/scenario=read_only/userとpasswordのUTF16整数配列/optional非nullfactor/required unsigned operation_timeout_ms（1..30000）を一つのrequestとして全admitする。unknown/duplicate/null/late invalidをruntime/Client::prepare前に拒否し、static PCML3programをcompileして最悪出力を予約する。self-checkはstdinを読まず3programを実compile/prepareし、固定5key JSONでnetwork=falseを報告する
- 原典/既存実測: rootはH2ProgramResearchLive/H2ServiceResearchLiveの原文を読み直し、L1/L6の2fresh実機経路へ接続した。QUSRJOBIのreceiver128、length128、JOBI0100幅8、現在job指定幅26、internal job幅16、error提供8、job比較範囲8..50は既存観測の事実である。getterはnoargs/明示37/整数+errno8で、0も正常。errno常時0を要求しない
- 再確認: internal jobの空文字をzero16と推測しない。actual bundled AS400Text.classをscratch抽出/CFRし、toBytesのpaddingを直読した。独自Javaから16byte空/26byte星を2freshで変換し、CCSID37の空16は全64、星prefix92と残り64を確認した。数値だけverification/source-current-job-text-t2.jsonへ記し、vendorコード/XML/コメントを持ち込まない。JREにjavapが無く、最初の明示javap呼出しは実行前に失敗したためCFRへ戻した。これをprotocol成功/失敗へ数えない
- 内部契約: native ClValue::qualifiedはCLの左から右であり、実cl::walk_valueがCDMLのqualifier順を反転してzipすることをrootが実読した。OBJはQSYS/QUSRJOBIの順に与え、CDML宣言順から推測して逆にしない
- 影響: authorはRust内部の新example/peerだけ、rootは原典/数値/独立blackbox/OS/工程を所有する。T2追加原典owner AS400Textへの探索1を数え、coding累計1とする。通常Cargo/製品へのJava/Node/live依存は追加しない

## D6: readonlyの成功と停止をcompiled mainで検証する
- 決定: 新probeは同じCommandClientに通常job3回/PCML job1回、通常command1回、service2/PCML service2、定義取得2要求とcached typed CL1要求を流す。11step/通常相関2..13の12要求、属性1/EndJob0を合成peerで検査し、job42byteとgetter整数は消去RAM内だけで比較する。getter0を正常に受け、errno9/i32最小値も独立metadataとして保持し、0や別経路での同値を要求しない
- 出力: top/step/closeは閉じた欄だけ。全入力/固定schema/資格情報/config/最悪出力をruntime前に検査し、raw/名前/本文/実識別子/digestを返さない。固定readonlyというscenario名は任意host業務のsandboxや定義取得の無副作用保証ではない。一般Rust低位APIの能力/上位認可は別責務
- 反証: 正常な長さ/RC/型のまま、2回目job/PCML getter/最後jobを異なる値にし、PCML service API拒否も別caseで停止を検査した。18種類のsource変更は全てmainを再buildしてからexact1行動失敗で検出し、2原文のSHA256を復元した。failureを正常closeで成功へ上書きしない。通常/compiled replay/Source/mutationの数を合算しない
- 初期補正: Cargo example重複宣言1、private row関数のshadowing E0618、testのchunks_exact lint、共有peer helperのunused lintを最小補正した。前2件のcompile拒否/lintを行動反証へ数えず、public API/Copy/Cloneを追加しない。PCML helperはgraphからviewを取り直す
- 留保: PCML jobだけのidentity不一致、より広い途中失敗/queue/close faultはT4/親統合の射程。native実ホストと全consumer統合はまだ未確認であり、子のpeer成功で空欄を埋めない。taskcheck各0、root追加探索1/author0、coding累計1。最終両OS/Node無し/self-check結果はverification/t2-verification.jsonへ記録し、strict/秘密検査/local commit/clean確認後にT3へ進む

## D7: 非blocking acceptとblockingな合成peer読取を分ける
- 背景: Linuxの全432とcompiled replayは成功したが、最初のWindows全行列はprogram_probeの2testでError10035/WouldBlockとなった。新peerのlistenerはbounded acceptのためnonblockingにする一方、accept後のstreamでblocking状態を明示せず、read_exactが即時拒否していた。失敗は最終Windows成功へ混ぜず、試験開始前環境エラーとも扱わない
- 決定: acceptの成功枝でstream.set_nonblocking(false)を明示してから既存5秒read/write期限を設定する。listenerの10秒accept期限は維持する。library/main/ABI/認証や会話期限は変更せず、合成fixtureの入出力設定を両OSで同期する
- 検証: actual Windows2testの行動失敗を記録し、修正後にLinux/Windowsの同fixtureを含む全行列とNode無しを同じ固定sourceで再実行する。先行Linuxと失敗Windowsは別証拠で、最終結果へ上書きして無かったことにしない。rootのR1/R2はこのfixture補正前の0件であり、補正はrootが5観点で確認し正式reviewの確認対象へ残す。上限を迂回した追加taskcheckはしない
- 影響: 予期しない追加implementation owner探索は無くT2 root1/author0、coding累計1を維持する。失敗logのOSユーザーパス等は追跡せず、固定分類/数値の要約だけをverificationへ残す
