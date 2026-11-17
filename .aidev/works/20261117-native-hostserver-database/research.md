# 調査: native database（進行中）

## 調査の問い

- Q1: 共通Client/Connectionとdatabaseの認証後設定/要求/返信の境界は何か
- Q2: server属性/functional level/RDB/CCSID/statement・RPB/ORS/marker handleをどう取得/利用するか
- Q3: prepare/describe/execute/open/fetch/終端・複数結果、warning/SQLCA/診断/更新件数をどう区別するか
- Q4: original/SQLDA/extended/super/variable formatとNULL・row/field境界は何か
- Q5: 数値/文字/バイナリ/純DBCS/Unicode/日時の表現・型対応/未対応・情報損失は何か
- Q6: LOB/locator/分割/現在長・実byte数/文字数、statement/transactionとの寿命は何か
- Q7: auto-commit/isolation/commit/rollback/statement close/cancelの順序・所有・失敗は何か
- Q8: RLE/旧圧縮/可変field圧縮と予算・返信の終端・相関をどう扱うか
- Q9: actual ACSの純粋な別経路/2fresh観測と安全SQL/QTEMP実機で何を確定できるか
- Q10: 新規native公開値/エラー/資源とpure/client feature、既存ownerと後続workflowの割当ては何か
- Q11: 両OS/Node無し/正常・境界・異常・意味変異、秘密/容量/取消の保証限界をどう検証するか

## 判明した事実（初期snapshot、調査完了ではない）

### F1: 現物の接続基盤と未実装範囲

`crates/hostserver/src/lib.rs`、`client/mod.rs`、`handshake/mod.rs::Service`、`client/connection.rs::Connection`をrootが開いた。Databaseの認証接続/metadata/closeはあるがSQL consumerは無い。Connectionは非Cloneでpublic raw送受信を持たない。crate-private `into_command_parts`はCommand以外を拒否して消費するため、databaseをCommand consumerへ渡す経路ではない。内部read-only棚卸しも同じ境界を確認した。SQL用handoff/業務owner/意味値/diagnosticは未実装で、実装場所の選択はdesignへ送る。

### F2: actual ACSの要求header/操作IDと方向ごとのCP

actual ACS bundled `jt400.jar`のmanifestを開き、Implementation-VersionはJTOpen21.0.6、Specification-Versionは7.6.0.3と確認した。これは実ホストVRMではない。scratchのCFR0.152出力`DBBaseRequestDS.initialize/lock/unlock/write`と`DBSQLRequestDS`を直読した。

要求は共通20byte＋template20byteでparameter開始40。bitmapは20、RPBは28/30/34、based-on ORSは32、marker descriptorは36、logical parameter countは38。各parameterはinclusive LL(u32)＋CP(u16)。DBSQLRequestDSはserver0xe004を設定する。操作IDはprepare0x1800、describe0x1801、describe-marker0x1802、prepare-describe0x1803、open-describe0x1804、execute0x1805、immediate0x1806、commit0x1807、rollback0x1808、connect0x1809、close0x180a、fetch0x180b、stream-fetch0x180c、prepare-execute0x180d、open-describe-fetch0x180e、end-stream0x1813、retrieve-LOB0x1816、write-LOB0x1817、cancel0x1818、free-LOB0x1819。全操作をnativeで対応済みという意味ではない。

request CPのstatement textは0x3807、extended textは0x3831、LOB locator/size/offset/dataは0x3818/0x3819/0x381a/0x381d。statement textの短い形式はCCSID u16＋byte length u16、長い形式はCCSID u16＋byte length u32（raw byte長cap0x200000）で、nativeの文字数と混同しない。replyの0x3807はSQLCAであり、同じCP番号を方向無しの単一意味にしない（DBBaseReplyDS.parse）。

### F3: 返信のSQL固有templateと保持対象

`DBBaseReplyDS.parse`、`DBReplyRequestedDS.hashCode`、`DBReplySQLCA`を直読。DBReplyRequestedDSの型IDは0x2800。返信も40byte開始で、offset20 u16 bit0がvariable-field圧縮、offset24 u32 high bitが圧縮、error classは34 u16、return codeは36 u32。SQLCA/host診断/row data/field format/marker format/LOB/current length/cursor attrs等を別に保持し、SQLCAは複数vectorである。SQLCA getterではSQLCodeがpayload+12、SQLSTATEが+131の5byte、ERRD1〜6は+96から4byteずつ。これらと一般ClientError/commandのu16 RCを同一視しない。SQLCA短形・format・row終端/警告等の全条件は未確認。

### F4: RLE writeのCFR不確定をbytecodeと2freshで解消

`DBBaseRequestDS.write`のCFR出力にはunstructured/GOTO警告があり、見た目のbranchを仕様へ断定しなかった。JDKの`jdk.jdeps/com.sun.tools.javap.Main -c -p`でactual class bytecodeを開いた。frame総長>1064、圧縮結果positive、40byte固定部を除いたpayloadに対する節約率>=10%かつ節約byte>=512で圧縮を使い、それ以外はplain側。圧縮時は40byteの後にCP0x3832/元payload長u32/escape0x1bのRLEを置く。圧縮を書いた後はplain writeをskipすることをoffset335のbranchで確認した。

rootの独立synthetic byte配列をactual DBSQLRequestDSのconstructor/setters/writeへ渡し、2fresh JVMで同じ5caseの閉metadataを得た（`verification/source-request-initial.json`）。small/plainとsmall/requestedは各98byte、large repeatedは97byte RLE、deterministic high-entropyは4178byte plain。全case physical write/flushは各1回。圧縮時もheader logical count4、圧縮payload展開後のparameterは4だった。network/native SQL成功/性能測定の主張ではない。

同観測のslice(array20,offset3,length8)では、LOB inner length8に対してouter領域はarray長20を予約した。nativeが同じpaddingを必要とするかは未確認で、Sourceの記憶や書込み内容をそのまま移植しない。

### F5: abstract class名と実行ownerを区別する

actual `AS400JDBCConnection`と`AS400JDBCPreparedStatement`はabstract、実行側は`AS400JDBCConnectionImpl`/`AS400JDBCPreparedStatementImpl`である。前者の名前だけを実装アンカーにしない。`ConnectionImpl.setProperties`はAS400のservice4接続後、setServerAttributesとlibraryList設定へ進む。setServerAttributesはDBSQLAttributesDS function8064を生成し、Source既定の送信CCSID13488等を選ぶが、巨大なmethodの全条件・native方針は未確認。

### F6: 取消はSourceでも別経路、対象はserver job

`AS400JDBCConnectionImpl.cancel(int)`を直読。server job identifierが有りserver functional level>=5のとき、新しいcancelConnectionをcancel用propertiesで作り、function0x1818にjob identifierを指定する。引数statement idをwireに識別子として送る実装ではない。control接続はfinally close、未対応条件では実要求を送らない。通常sendAndReceiveはheld requestとの連結、圧縮要求/返信bit設定、server送受信、reply.parseを行い、I/O失敗時に切断する。

nativeの明示cancel用control経路を「自動再試行/正常化」と混同せず、資格情報/対象・同job/active操作の寿命・cancel ackの意味・raceと会話再利用を調べる必要がある。機能level判定をホストVRMだけへ置換しない。現時点で取消のnative設計/実測は未確認。

### F7: transport予算はexchange単位、業務予算は未実装

rootが`client/frame.rs::Budget::new/receive`、`connection.rs::Exchange::{next_frame,finish}`を開いた。64frame/32MiBは一つのexchangeの累積で、各新exchangeは新Budgetを持つ。取消/失敗はsocketを返さず、service decoderが完了を判断したfinishだけが次操作へ返す。全SQL会話や全fetch寿命の固定capと断定しない。SQL row/metadata/LOBの保持/作業予算は未実装。既存`program::limits::Budget`はProgram/XML/PCML resourceで、SQL共通予算であるという根拠は無い。

### F8: 属性設定・RPB・descriptorは別の操作群

actual `DBSQLAttributesDS`、`DBSQLRPBDS`、`DBSQLDescriptorDS`、`ConnectionImpl.setServerAttributes`をrootが開いた。属性set/retrieveは0x1f80/0x1f81、RPB create/create-based/delete/change/resetは0x1d00〜0x1d04。属性のclient CCSIDはCP0x3801、functional level0x3803、auto-commit0x3824（1byte E8/D5）、extended format0x3821、client support0x3825、locator persistence0x3830である。CP0x3807はRPBのstatement text、SQLRequestのtext、SQL replyのSQLCA、属性のdate formatという別の意味を持つ。方向だけでなく操作群を含めて分類する。

`ConnectionImpl.setServerAttributes`は実際のreply server attributesからCCSID/VRM/functional level/job identifier/RDB名を得る。`DBReplyServerAttributes`の基点はCP開始+8で、server CCSIDは+19 unsigned16、functional levelは+50の10byte、job identifierは+88の26byte。VRMは同じserver-attributes基点に対する+51/+53/+55の各byteの下位nibbleから構成する実装で、sign-onのu32 VRM配置と同一視しない。機能level>=5でcancel対象jobを保持する。default send CCSID13488、extended format F2、locator persistence1などは条件付きSource設定であり、その値を無条件にnative既定へ決めたわけではない。

### F9: reply typeのdispatchとprepare/execute経路

`ClientAccessDataStream.construct/hashCode/getReqRepID`をrootが直読。prototype検索はheader18..19のIDで行い、`DBReplyRequestedDS.hashCode`の0x2800と対応する。F3の型IDは単なるJava内部定数だけではなくwire reply IDとしてdispatchされる。NoThreadServer.sendは相関を採番してrequestへ設定しreceive(correlation)へ進む。ThreadedServerの採番は0を飛ばすがNoThreadServerはAtomicInteger.incrementAndGetであり、両者のwrap条件が同一だと断定しない。

`AS400JDBCStatement.commonPrepare`はRPB同期後0x1803へstatement text/type/prepare option等を渡す。`AS400JDBCPreparedStatementImpl`はconstructorでcommonPrepareし、marker descriptorと設定済みparameterを別に持つ。`Statement.commonExecute`は結果を開く場合0x1804又はprefetch付き0x180e、結果無しでは0x1805を使い、SQLCA vector/row data/cursor属性/transaction応答を個別処理する。全SQLをexecute-immediate一種類へ落とす根拠は無い。descriptor変更やfetch終端の全条件は引続き調査中。

### F10: row formatは一種類ではなく、NULLは値領域と別

actual `DBSQLDADataFormat`、`DBExtendedDataFormat`、`DBSuperExtendedDataFormat`、`DBExtendedData`をrootが開いた。SQLDAは16byte固定部＋80byte/field、extendedは16＋64/field、super extendedは16＋48/fieldとfield相対offsetのvariable情報。extendedはcount+4 u32、record size+12 u32、各fieldのtype+18 u16/length+20 u32/scale+24 u16/precision+26 u16/CCSID+28 u16（これらはformat先頭基点の第0field位置。第i fieldは各offsetにi×64を加算）であり、SQLDAとoffsetを混ぜない。

extended rowは20byte固定部の後に全row×column×indicator-sizeの領域、続いてrow data。headerはrow count+4 u32、column count+8 u16、indicator size+10 u16、row size+16 u32。indicator size0ならSource getterは0、それ以外はrow/column位置のsigned16を読む。variable-field compression有りではrow別offset表を使うため、常にrow index×row sizeで位置を決めることはできない。Sourceはallocation前のnative予算/全境界検査を保証する実装ではない。これらのnative checked算術/保持予算はdesignで定める。型・null indicatorの全意味と別経路synthetic観測は未完了。

### F11: transaction設定はlocator寿命と連動する

`JDTransactionManager::{commit,rollback,setAutoCommit,setRequestLocatorPersistence,getCommitMode}`をrootが直読。commit0x1807はhold indicatorを含み、rollback0x1808もhold indicatorを含む。成功後にlocal active状態を解く。false→true auto-commit時にactive local transactionが有れば先にcommitする。設定は0x1f80のauto-commit E8/D5とcommitment parser option、必要ならlocator persistenceを送る。Sourceはpersistence変更のhost拒否時に同設定を除いて再送する分岐を持つが、新規nativeの自動再送許可を意味しない。内部commit modeとserver modeはCHG/CSの1/2を入れ替えるため、JDBC isolation整数をそのままwireへ置く根拠は無い。

### F12: 最初の安全SQL観測は文字列型/CCSIDの誤った組み合わせで拒否

`verification/source-read-initial-rejection.json`はactual bundled JTOpenの新規JVM1回。認証・属性交換は完了、最初の定数VALUES中のVARCHAR CCSID1200を含むqueryがSQLSTATE22522/code-189で拒否され、行比較へ到達しなかった。helperはここで止まり2回目を実行せず、接続のlocal closeだけ確認した。失敗を成功反復へ数えない。SQL全文/応答本文/host識別子は残していない。当該失敗の観測時点ではVARCHAR CCSID1208へ明示変更した別の観測を準備中だった。後続の結果はF13へ別記し、本失敗記録を成功へ書き換えない。

### F13: 定数SQLの通常/marker経路を2fresh実機で確認

`verification/source-read-constant.json`。actual bundled JTOpen21.0.6の`AS400JDBCDriver.connect(AS400,false)`で、env供給の明示資格情報・GUI off・supplied profile限定・thread off・login/read timeout10秒を指定し、2つの新規JVMで各1接続。最初のVARCHAR CCSID1200を含むqueryから、定数/marker両方の文字列宣言をVARCHAR CCSID1208へ変更した。statement経路1rowとprepared statementを2回reuseする経路の各1rowについて、5列の整数42、DECIMAL(9,3)の123.450、Unicode日本語、3byte binary、SQL NULLをRAMで期待値と比較し、各結果の終端も確認した。別の定数queryでleap-day date/time/microsecond timestampを比較した。両runとも全比較とlocal closeに成功、stderr無し、プロセスexit0。記録は期待値との一致/列数/precision/scale/経路回数のみで、host実値やwire/識別子/digestは含まない。

これはSourceの安全な基本read-only成功であり、native SQL、LOB/transaction/update count/取消、全SQL型や全CCSID、host側job終了ackを確認した意味ではない。最初の拒否はF12として保持する。`Driver.connect(AS400)`はcloneするが明示false overloadは同AS400を使うこと、connection初期化/属性交換/共通prepare/executeの呼出しをrootがactual sourceで確認してから実行した。

### F14: 配置の別経路観測とSourceの小数情報欠落

`verification/source-layout-initial.json`。rootが独立したbig-endian synthetic fixtureを作り、actual bundled classのoverlay/getterへ渡して2fresh JVMで比較した。origin7の非ゼロ基点、original(8＋54/field)/extended(16＋64/field)/super extended(16＋48/field)の各2列、SQLDAのpacked decimal9,3の5byteとvargraphicの2byte長prefix込み12byte、extended rowのindicator/row data分離を確認した。これはhost発行の全formatやvariable-field compressionの全意味を確定するものではない。

同じ2fresh pure観測でactual `SQLDecimal(9,3).set(BigDecimal(1.2349), null, -1)`後の`getBigDecimal(-1)`は1.234で、入力と一致しなかった。rootは`SQLDecimal.set`/`SQLNumeric.set`のscale切捨てと上限clamp分岐を直読済みで、少なくとも前者のscale情報欠落を実測した。native要件の「暗黙丸め/切捨てをしない」は維持し、ACSから同じ情報欠落を取り込む根拠にしない。clamp等の未測定branchは実測済みと書かない。

### F15: LOB低位操作は同会話のlocatorとstatement IDを持つ

actual `SQLBlobLocator`→`JDLobLocator`、`AS400JDBCBlobLocator`、`AS400JDBCClobLocator`、`AS400JDBCInputStream`をrootが直読。JDLobLocatorはconnection/id/handle/maxLength/graphic/columnIndexを持つ。length問い合わせはretrieve0x1816でrequested size/start offset0、current-length要求F1、locator/必要なcolumn indexを送る。通常取得も0x1816、書込み0x1817はlocator/offset/size/data/truncateを送り、graphicではsizeをbyte長÷2にする。Sourceはoffset>signed32上限をclampするが、nativeの情報を捨てるclamp許可ではない。

free0x1819はSourceではVRM>=6.1、locatorを指定する。`JDLobLocator.free`にはreply error class/return codeを検査する処理が無い一方、public Blob.freeは返却後local handleをnullへする。nativeが同じ意味でremote解放成功を主張する根拠にはできない。InputStream.closeはlocal closedフラグだけでlocator free/remote job終了ではない。LOB実機、locator失効/transaction間の寿命、分割単位・文字decoder継続は引続き調査中。

### F16: CLOBのpublic値の型をwire返却形式と混同しない

最初のtiny LOB probeはstage1で失敗したが、診断stageが粗く原因未分類のまま保存した。初回の厳密な失敗箇所は後から確定していない。続くinstrumented tiny/large観測では、`getClob`返却が必ずlocatorというhelper assertionを満たさず、BLOB public locator=true、CLOB public inline=trueを得た（`verification/source-lob-{initial-incomplete,tiny-shape,large-getclob-shape}.json`）。いずれも全LOB検証成功へ数えない。大きくすればlocatorになる、という仮定も採用しない。

rootがactual `SQLClobLocator.getClob/getObject/getCharacterStream`を開くと、`getClob`はmixed CCSIDでlocator全体を取得してメモリーClobへ変換する一方、`getObject`はlocator wrapperを返す。したがってこのpublic inline値はhostのinline wire返却を証明しない。instrumented runで特定したgetterの前提を破棄して、同じ値のlocator経路とpublic materialization経路を分けた。

### F17: BLOB/CLOBのlocator読取りと単位を2fresh実機で確認

`verification/source-lob-read-constant.json`。Sourceのpropertiesはactual JDPropertiesで確認した`lob threshold=1`、`extended dynamic=false`、`libraries`空。SQLは定数BLOB3byteとCCSID1208の日本語4 UTF16 unitを1024反復したCLOBのみ。2fresh JVMの各新規接続で、BLOB/getObject-CLOBがlocator wrapperであること、BLOBの一括/1byteごとのstream読取り・終端、CLOBの一括substring/1 UTF16 unitごとのReader・終端・getClobのメモリー値との一致を確認した。CLOBが報告したlengthは10240で、期待UTF8 byte数10240と同じであり期待UTF16 unit数4096ではなかった。host LOB lengthを全型でUnicode文字数と扱わない。

Blob/Clob.free後のpublic lengthがHY010になること、connection local close/exit0/stderr無しも両runで確認した。Source.freeのreply RC検査は無い（F15）ため、remote free ackを検査したという記録にはしていない。任意位置のCLOB substring/分割byte境界、write/truncate、commit/rollbackによる失効、native consumerの成功は未確認。

### F18: resultのEOF/診断・複数結果は単一boolへ落とせない

actual `JDServerRowCache.fetch`は0x180bとfetch-scroll/必要block設定を送り、error class1/RC100、class2/701をend block、class2/700をend＋cursor closedとして扱う。data無しでもcached0/endにする。行dataが有るend blockも保持するため、RC100でdataを無条件破棄する根拠は無い。`Statement.commonExecute`はSQLCA ERRD3をupdate count/row見積り、CALLのERRD2をresult数に使い、ERRD6/ERRPの条件によっては取得済みrowとsaved exceptionを併存させる。

`Statement.getMoreResults`は先のresultをcloseし、残りが有る場合0x1804で次のformat/cursor属性を得る。`JDCursor.close`は0x180a、RPB/descriptor cleanupは別操作。`ConnectionImpl.send`/sendAndHoldはORS0の場合にreplyを待たず送信又は後続へ連結する。これをnativeのremote cleanup ackにしない。`JDServerRow`ではtype bit0をnullable属性、type & 0xfffeを型dispatchに使う。row indicator -1はNULL、-2はmapping errorで、Source.isNullは両者trueになるがisDataMappingErrorは-2を別に示す。nativeで-2を正常NULLへ黙って補完しない。marker側-5/defaultと-7/unassignedもNULLと別である。

### F19: markerの実wireと最終row付きEOFを2freshで確認

`verification/source-wire-read-constant.json`。rootのbounded RAM teeをSource認証/属性交換後の既存NoThreadServer入出力streamへ挿入し、元streamへそのまま委譲した。SQLは整数markerの定数VALUES一つで、圧縮/prefetch/variable-field圧縮/package拡張を明示OFF。rawは各方向1MiB capのRAMのみ、元streamを戻してcloseし、capture配列を消去した。保存したのは操作ID/ORS/CP/長さ/RCのみで、本文/相関値/statement名/host識別子/digestは出していない。性能/時計測定ではなく、並行Cargo/通常test無しの逐次runである。

2freshは同じ9 request/4 replyだった。RPB create0x1d00(ORS0)→prepare-describe0x1803→descriptor change0x1e00(ORS0)→open0x1804→fetch0x180b→cursor close0x180a(ORS0)→descriptor delete0x1e01(ORS0)→RPB delete0x1d02(ORS0x80000000)→result-set delete0x1f01(ORS0)。prepare返信はSQLCA/CP0x3812 super extended result format/CP0x3813 marker format、open返信はSQLCA/cursor attrs、fetch返信はclass2/RC701でCP0x380e extended row dataを伴った。high-level getterで42の1rowと終端を確認済みで、end条件が最終dataと併存する実例となった。最後の40byte replyはclass0/RC0/parameter無し。ORS0 cleanup群について個別remote ackが有ったという意味ではない。

### F20: 接続専有の検証資産に使える一時表の規範

IBM i 7.3 SQL programmingの「Declaring a global temporary table」（印刷p23/PDF page34）をrootが開いた。DECLARE GLOBAL TEMPORARY TABLEは現session専用・catalog非掲載・他sessionから共有不可で、session終了時に行/表が消える。作成先はQTEMPで、修飾参照はSESSION又はQTEMP、DROPも可能とされる。[IBM SQL programming 7.3](https://www.ibm.com/docs/ssw_ibm_i_73/sqlp/rbafypdf.pdf)。7.5/7.4 web版は403で全文を取得できておらず、7.5本文を読んだとは記録しない。ホストでの実際の宣言/commit/rollback/drop条件・このSource接続の寿命は別に測る。

### F21: 専有一時表でupdate count/transaction要求を観測、rollbackによる復元は未証明

`verification/source-transaction-owned.json`はSource2fresh JVM。各runでWITH REPLACE無しのDECLARE成功を確認したQTEMP内fixtureだけへ操作し、同じserver objectであることを検査した。READ_COMMITTED、CLOSE_CURSORS_AT_COMMIT、auto-commit falseを明示。INSERT後commitで1row維持、次のINSERTで2row、rollback後も2row、その後INSERT＋auto-commit trueで3row、UPDATE/DELETEの返却件数は各3だった。最後は同会話でDROPが返り、再SELECTがSQLSTATE42704/code-204で不存在となり、local closeにも成功した。既存/shared表は使用していない。

認証後のbounded RAM captureは、auto-commit falseのCP0x3824=D5、commit parser option0x380e=1、locator persistence0x3830=1と、commit0x1807/rollback0x1808のhold CP0x380f=0を両runで観測した。auto-commit trueへの変更はE8/parser0/persistence0の後、persistenceを除く属性要求も続いた。actual Sourceにはpersistence設定拒否後に除いて再送する分岐がある（F11）が、このmetadataは当該reply RC自体を保存していないため拒否理由/分類は未確定。

重要: rollback後の表内容は元の1rowへ戻らず2rowを保持した。これを「変更が取り消された」と書かない。NOT LOGGEDの一時表/NCで開かれた表/HOLD条件と通常のlogged表は別であり、通常tableのrollback効果は未確認。初回helperはrollback後0又は1rowという未確認assertionで失敗した（source-transaction-initial-incomplete.json）。診断を細分化したsingle runはprocess0/cleanup完了だったがcollectorの旧frame形と不一致だった（source-transaction-diagnostic-single.json）。その後、観測形とcollectorを明示同期して上記2freshを取得し、失敗を成功反復へ混ぜていない。

### F22: native SQL型ID・長さ単位と数値/日時の根拠索引

rootがactual `SQLDataFactory.newData`、`JDServerRow`、`SQLSmallint/SQLInteger/SQLBigint/SQLReal/SQLDouble`のraw conversion、`SQLDecimal/SQLNumeric`、`SQLVarcharBase/SQLVargraphic/SQLGraphic`、`SQLDate/SQLTime/SQLTimestamp`の該当変換を開いた。factの対応は以下で、nativeの対応範囲決定ではない。

| masked native type | Sourceの値/幅の扱い |
|---|---|
| 500/496/492 | signed16/32/64 big endian。small/intにはmetadata scaleを持つconstructorもある |
| 480 | field length4はReal、それ以外はDouble。NaN bit roundtripの情報欠落はF23でpure観測 |
| 484/488 | packed/zoned decimal、precision/scaleを別保持。Sourceのlossy set分岐はF14参照 |
| 452/448/456 | CHAR/VARCHAR/LONG VARCHAR。CCSID65535かつtranslateBinary offではbit-dataへ分岐 |
| 468/464/472 | GRAPHIC/VARGRAPHIC/LONG VARGRAPHIC。CCSID1200/65535などで別constructorと単位を使う |
| 912/908 | BINARY/VARBINARY（後者のfield幅には2byte prefix） |
| 384/388/392 | DATE/TIME/TIMESTAMP。date/timeの形式設定、timestampのfield lengthが変換に影響する |
| 404/408/412 | inline BLOB/CLOB/DBCLOB、field長から4byteのprefixを除く |
| 960/964/968 | BLOB/CLOB/DBCLOB locator。wire handleは4byte |
| 2436/904/996/988,2452/10000 | boolean/rowid/decfloat/XML locator/array。未対応を別型へ黙って落とす根拠は無い |

`SQLVarcharBase`はprefix u16×bytesPerCharacterをhost byte長にする。VARCHARは1、VARGRAPHICは2であり、prefixを常にbyte数やUnicode scalar数と扱わない。`SQLTimestamp`は19byteの日時位置と20以降のfractionを読み、最大12桁をpicosのlongへ保持する。Java Timestampのナノ秒だけをnativeの全精度と決めない。dateはconnection/descriptor形式に従い、ISO形式のyear/month/dayと他形式を同じoffsetにしない。Source raw変換の緩いdigit/区切り検査はnativeの不正入力受入れを要求するものではない。型全域・境界・DBCS/float/日時12桁等の別経路実測は残る。

### F23: 浮動小数点NaNのpayload欠落もpure2freshで確認

actual `SQLReal/SQLDouble`のraw conversionと`BinaryConverter.floatToByteArray/doubleToByteArray`をrootが直読した。後者はJavaのcanonical NaNを作るbits変換を使う。`verification/source-float-initial.json`では、非ゼロorigin3の独立quiet-NaN byte入力を各SQL型でdecode→encodeし、2freshでf32/f64ともpayloadがcanonical化することを確認した。negative zeroは両幅ともbitが残った。wire上に任意NaN payloadが実ホストから届くことやhostが受け付けることは未確認。nativeは要件の情報非欠落に従い、bit表現を勝手に正規化する根拠にしない。

### F24: 出力locatorをそのまま書けるという仮定は未成立

`verification/source-lob-output-write-rejection.json`は定数結果BLOB/CLOBに対するwrite実験の最初の1fresh。locatorと初期読取り確認後、最初のBlob.setBytesがSQLSTATE HY001/code-814で失敗した。後続のtruncate/append/CLOB writeは未到達で、collectorは2回目へ進めていない。helperのwrite_completion_unknownは送信前に立て、正常return時だけ落とす保守的な状態であり、hostで部分変更が起きたという証拠ではない。local closeは確認、remote free ackは未確認。

rootはactual PreparedStatementImplのsetValue/setBinaryStreamとSQLBlobLocator.writeToServerを開き、input LOBはmarker formatが返すhandleを設定し、executeのraw変換前にそのhandleへ0x1817で内容を送る別経路であることを確認した。出力locator拒否の理由や、input-marker writeの実機結果はまだ未確認。両方向の能力を同一視せず、次にinput側を検証する。既存/shared表へ書く実験へ切り替えない。

## 影響範囲

pure database codec/値、client内部Database handoff/消費owner、strict codec/秘密・予算の参照元、phase/errorと対の検証probe、通常/実機検証資産と公開reference。SQL/Connection以外の既存domainへ不用意な能力や認可入口を足さない。

## 実現性 / リスク

Q2〜Q11の詳細は調査中。raw headerと一部constructorの確認だけでSQL実行/LOB/transactionの実現性や全対応を断定しない。CFRの構造化失敗はbytecode/別観測へ戻る。実機はroot専管、秘密envを読まず明示process入力、Source生wire/実値はRAM以外へ保存しない。programのGUI保留は維持し、通常desktopを確認したら同workへ戻る。

## 実装アンカー（現物の索引、設計ではない）

- A1: `src/handshake/mod.rs::Service::Database`、`client/mod.rs::Client::{prepare,connect}`、`client/bootstrap.rs::connect` — 認証済み接続までの既存owner
- A2: `client/connection.rs::Connection::{metadata,authenticated_version,into_command_parts,close}`、`FramedConnection`/`Exchange` — private I/Oと明示handoff/完了。Database handoffは未実装
- A3: `client/config.rs::Deadline`、`client/error.rs::{Delivery,Phase,ClientError}`、`client/frame.rs::Budget` — 汎用期限/固定分類とexchange境界。SQL phase/意味errorは未実装
- A4: `crates/ebcdic/src/strict.rs::StrictCodec`、`hostserver/src/secret.rs::SecretBytes` — pure strict変換/消去owner。容量の先課金はcaller責務
- A5: `program/values.rs::{Value,ValueType,Decimal}`、`program/limits.rs::{ProgramLimits,Budget}` — 現在はProgram所属。SQLへ直接同一視せず共有核の正しいownerをdesignで決める
- A6: `hostserver/src/wire.rs::{Header,FrameView}` — 共通header/LL-CP view。SQL template/圧縮/bodyの解釈を確認してから消費する
- A7: `client/connection.rs`のexchange/counter/cap/drop/wrong-service試験、`client_auth.rs`、`strict_allocation.rs` — 既存通常回帰の索引。各fileの具体行は内部棚卸しをrootが確認して後段tasksへ絞る
- A8: actual ACS `DBBaseRequestDS/DBSQLRequestDS/DBBaseReplyDS/DBReplyRequestedDS/DBReplySQLCA` — F2〜F4の一次根拠。scratchはリポジトリ外で、source表現は移さない
- A9: actual `AS400JDBCConnectionImpl::{setProperties,setServerAttributes,sendAndReceive,cancel}`、`JDTransactionManager`、statement/result/LOBのImpl — 完全な読了ではない。cancel以外の詳細を引続き調べる
- A10: `examples/support/mod.rs::{phase_name,maximum_failure}`、`scripts/hostserver_program/contract.py`と語彙sync試験 — common Phase/Errorを変える場合の対資産。SQL追加を他probeへ未同期にしない
- A11: database codec/client/資源/typed result/SQL probe — 未特定（調査中、codingへ未調査のまま渡さない）

## 実装時の注意

既存CommandのOperationGuard/RC再利用表をSQL規則へ転用しない。型/CCSID/LOB/transactionの詳細を原典・安全実機で確定する。RLE request bitmapとreply圧縮、variable/old圧縮は別の条件。rawとtyped・host RCとSQLCA・closeとremote完了を分け、未知を成功で埋めない。

## designへの申し送り

まだdesignへ進まない。Q2〜Q11の未確定を潰し、Sourceの安全実機/純粋別経路を複数freshで検証してから対応型/機能matrix、資源/予算/取消とerror ownerを選ぶ。UIは本workの対象外。programの保留GUIは解除後に再開し、完了へ偽装しない。
