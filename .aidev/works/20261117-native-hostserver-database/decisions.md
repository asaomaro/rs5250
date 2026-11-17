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
