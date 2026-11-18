# 調査: native database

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

## 判明した事実（F1以降の追加観測で初期未確認を更新）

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

actual `DBSQLDADataFormat`、`DBExtendedDataFormat`、`DBSuperExtendedDataFormat`、`DBExtendedData`をrootが開いた。SQLDAは16byte固定部＋80byte/field、extendedは16＋64/field、super extendedは16＋48/fieldとfield相対offsetのvariable情報。~~extendedはcount/record/length/scale/precisionをunsignedとしていた~~（F52のactual getter再確認で訂正）。extendedはcount+4 i32、record size+12 i32、各fieldのtype+18 u16/length+20 i32/scale+24 i16/precision+26 i16/CCSID+28 u16（これらはformat先頭基点の第0field位置。第i fieldは各offsetにi×64を加算）であり、SQLDAとoffsetを混ぜない。

extended rowは20byte固定部の後に全row×column×indicator-sizeの領域、続いてrow data。~~row headerのcount/dimensionsをunsignedとしていた~~（F54で訂正）。headerはrow count+4 i32、column count+8 i16、indicator size+10 i16、row size+16 i32。indicator size0ならSource getterは0、それ以外はrow/column位置のsigned16を読む。variable-field compression有りではrow別offset表を使うため、常にrow index×row sizeで位置を決めることはできない。Sourceはallocation前のnative予算/全境界検査を保証する実装ではない。これらのnative checked算術/保持予算はdesignで定める。型・null indicatorの全意味と別経路synthetic観測は未完了。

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

### F25: input locatorのwrite/overwrite/truncate/appendを2freshで確認

`verification/source-lob-input-initial.json`はpreparedな定数queryのBLOB/CLOB markerが各locator型であることを確認し、各2回のsetBytes/setString→execute→値一致/終端を2freshで測った。BLOB3/513byte、CCSID37のCLOB4/514byteで、各runの0x1817要求は4回。SQL本文にshared表は無い。

`verification/source-lob-input-writes.json`では同じ2回の通常経路に続き、同会話/statementのmarker由来JDLobLocatorをrootが明示借用した。BLOBは初期3byte→offset1上書き1byte→offset2からempty＋truncate→offset2に1byte追記、CLOBはCCSID37でABCD→offset1のXY上書き→offset3からempty＋truncate→offset3へZ追記。各操作後にcurrent lengthとretrieveDataのbyte内容を独立期待値とRAMで比較し、2freshとも全8回の直接write/read比較に成功した。全0x1817は通常4＋直接8の12回/新規接続。CLOBは単一byte文字であり、mixed/UTF8の任意位置writeを証明しない。

両runともlocal close/exit0/stderr無し、helperのwrite completion unknown=false。outgoing captureは認証後・bounded RAMだけ。出力locatorへの拒否F24と矛盾せず、結果由来と入力descriptor由来の能力を区別する材料である。statement close後/transaction跨ぎ・free ack/途中失敗・native実装の成功は未確認。

### F26: cancel APIのreturnと処理の中断は別、own-job delayでは早期中断しなかった

`verification/source-cancel-delay.json`はSource2fresh。Source functional level>=5を確認し、QSYS2.QCMDEXCの定数QSYS/DLYJOB 2秒が1500ms以上/10000ms未満で返るbaselineを先に取った。同会話の別workerに15秒delayを送信し、元streamへ実flush済みかつ1秒後もworker未完了であることを確認して、`AS400JDBCConnectionImpl.cancel(0)`を呼んだ。各worker/cancel/read/processの待ちは有界、captureは認証後RAMのみで元streamへ委譲し、rawは保存しなかった。並行Cargo/通常testは回していない。

2freshともcancel methodは返ったが、workerはSQL例外無しのnormal_return/code0で、request flushから14000ms未満には完了しなかった。その後にworker joinと同会話のVALUES42成功、local closeを確認した。この実験ではCL delayの早期中断を証明できず、cancel API returnを「処理が中断された」やremote job終了ackにしてはいけない。CPU query/lock待ち等の純SQLの中断/部分副作用は未確認。Source Statement.cancelはconnection cancel後にlocal cancelledフラグとresult closeも行うが、当観測はConnectionImpl.cancelのみで、それらのlocal動作へ成果を配賦しない。

QSYS2.QCMDEXCがCLを実行する説明は[IBM Support](https://www.ibm.com/support/pages/qsys2qcmdexc)、DLYJOBがcurrent jobを指定秒数待たせる説明は[IBM DLYJOB](https://www.ibm.com/docs/en/i/7.5.0?topic=d-delay-job)をrootが確認した。本文403だった個別procedureの全引数/全版の保証は読了扱いにせず、定数CALLの可否は本実機baselineで確認した。

### F27: 演算異常は例外だけでなくmapping-error cell＋警告として届く

`verification/source-diagnostic-mapping.json`はSource2fresh。定数VALUESの1と0を行にして10で除すread-only queryを、prefetch false/fetch size1で読み取った。両runは2行、正常値10が1cell、public getterではNULLになるmapping error cellが1つで、例外は無かった。Sourceの実`wasDataMappingError_`をRAMで確認し、SQLWarningは01564/code802と01004/code0の2件だった。同じ会話で後続VALUES42とlocal closeも成功した。行を保持したままのerror/warning例であり、通常NULL1個だけとして返すと意味を失う。

rootがactual `ResultSet.getValue/testDataTruncation`と`JDServerRow.isNull/isDataMappingError`を直読し、indicator -2でpublic値がnull/wasNullになると同時にmapping flagを別保持し、getterがtruncation warningをpostすることを確認した。最初のhelperは演算エラーが必ず22xxx例外になる未確認assertionでstage1失敗した（source-diagnostic-initial-incomplete.json）。初回の厳密な失敗箇所を後から捏造せず、instrumented2freshで確認した情報を別に残す。nativeも「exception無し＝全cell正常」と判定しない。

### F28: SQLDAはpackage内の索引、variable rowは別形式

rootがactual class binaryの参照文字列を全走査し、DBSQLDADataFormatの参照は同classとDBReplyPackageInfoにあることを確認して、DBReplyPackageInfoのconstructor/getDataFormat/getParameterMarkerFormatを直読した。packageのentry別offset/lengthからSQLDAをoverlayする経路で、DBBaseReplyDSの通常result/marker CPへSQLDAを直接割り当てる根拠は無い。検索だけで仕様不在を断定せず、呼び出し実体と分けている。

DBOriginalDataは14byte固定部＋全rowのindicator＋row dataで、extendedの20byte固定部と混ぜない。DBVariableDataはCP0x3901、row count1、column descriptorごとのindicator/data領域を持ち、array descriptorとscalar descriptorは別である。変換/資源の全条件やnative array対応を確定したわけではない。通常scalar resultとarray/variable形式を無判定で同じstride処理へ渡さない。

rootがConvTableReaderのcache fillを開いたところ、UTF8は最大3byteのleftoversを次readへ持ち越し、Unicode系やDBCSでも末尾境界の処理を持つ。StrictCodecは現状full-value walkerで、毎chunkを独立した完結文字列と扱うAPIではない（crates/ebcdic/src/strict.rs）。F17の日本語CLOB Reader成功だけで、nativeのchunk decoderが実装済みとはしない。

### F29: SQL scalarの長さ/精度とscale付き整数の情報欠落をpure2freshで確認

`verification/source-scalar-initial.json`。rootがactual JDPropertiesのconstructorとConnectionImpl.getProperties、SQLConversionSettingsのconstructor/getterを開いた上で、system/socketを一切設定しないsynthetic settings ownerを作り、actual SQL型へ独立fixtureを渡した。2freshとも、Booleanのwire F0/F1とfalse/true、packed decimal63桁/scale31、ISO date/time、timestamp32byte/12桁fractionのraw roundtripが一致した。SQLBooleanはF0以外をtrueと読む実装だが、当観測は正常F0/F1の2値だけで、不正byte全域を検証した意味ではない。

可変文字列はUTF8/1208、mixed EBCDIC930、pure DBCS300、UTF16BE1200の4系統でprefix/文字値/raw roundtripを比較した。VARGRAPHIC/NVARCHARは2byte unitのprefix、補助scalarを含むUTF16でもunit数とscalar数を混同しないことを確認した。hostに全CCSID/型が届いたという証拠ではない。

actual SQLInteger(scale2)へraw signed32の12345をdecodeするとBigDecimalは123.45になるが、同じobjectのraw re-encodeは123になった。rootはSQLInteger/SQLSmallintのraw decodeでscaled BigDecimalと整数memberを別に設定する処理を直読し、前者の情報欠落を2freshで測った。nativeでmetadata scaleを捨てる根拠にせず、unscaled整数とscaleを保持して検査する。scale付き整数が実ホストの通常queryで返る条件は未確認である。

### F30: output locatorの失効とfreeの負RCを2fresh実機で確認

`verification/source-lob-lifetime.json`はSource2fresh、default auto-commit/hold設定・lob threshold1・圧縮OFF、定数BLOBの3scenario/接続。result close後の同じBlob読取りはHY001/-815、statement close後はHY001/-401、activeなresultで明示freeした後に元のJDLobLocatorを使った直接readはHY001/-815で拒否された。いずれも後続VALUES42が成功した。cached lengthでlocal失効を判定せず、実retrieveを発行した観測である。別hold/isolation/commit/rollback条件、row間の寿命にはこの結論を拡張しない。

rootの認証後bounded RAM tapが、free0x1819の要求と返信をRAM内の相関で結んだ。result close後のfreeはclass2/RC-816、statement close後はclass7/RC-401、active resultでのfreeはclass0/RC0だった。Source public freeは最初の2つでも戻ったため、F15の「reply RCを検査しない」が実際の失敗を隠す例として確認できた。追跡JSONは操作ID/RC/相関一致の結果だけで、相関値・LOC handle・本文・host識別子は保存しない。nativeのcleanupは正常returnだけでなくreply RCとlocal失効/known already-goneを区別する必要がある。

### F31: 次row/EOFだけではoutput locatorを失効させない

`verification/source-lob-rows.json`はSource2fresh、default auto-commit/hold・prefetch false/fetch size1、互いに異なる定数BLOBを2行で取得した。1行目のBlobは2行目へ進んでも1行目の値を保持し、2行目の値へ変わらなかった。2行目もEOF確認後に読めた。resultを閉じる前に各Blobをfreeし、両freeのreplyはclass0/RC0、後続VALUES42/local closeも成功した。実LOC handle/値はRAM比較だけで、追跡は比較結果と既知の試験条件のみ。

F30のresult closeによる失効と併せ、nativeで単純に「次fetchしたら前rowの全locatorを失効」「EOFならresult close済み」と扱う根拠は無い。outputはresult/cursorの寿命、inputはmarker/statementの寿命を分けて設計する。全hold/commit/別query条件の寿命を確定した意味ではない。

### F32: statement typeと診断要求の実際の操作群

rootがactual `JDSQLStatement`のconstructor/getNativeType、`JDError.getReason/getSQLState`を開いた。native typeの初期値は1で、SELECT/WITH/VALUES系は2、CALLは3、CONNECT/CONNECTION/DISCONNECT/非SAVEPOINT RELEASEは6、特殊なblocked INSERTは7、SETは0にする。typeを0=その他と決める根拠は無い。Sourceのtokenizer/escape変換/SQL書換えをnew native APIの互換仕様として取り込むことはしない。hostのstatement type要求と、利用側のquery/result shape・marker実数は区別してdesignで入口を定める。

Sourceの追加診断照会はDBSQLResultSetDSの0x1f00で、JDError.getReasonはmessage ID/first text/SQLCA（full指定時second textも）、getSQLStateはSQLCAをORSで要求する。SQLCAが常に最初のreplyにあるという前提を置かず、保存されたstatement結果への同会話の照会と、SQL実行の再送を混同しない。DBNativeDatabaseRequestDSは別server E005の操作群で、要求番号がSQLと重なるため診断照会と同一視しない。既存FramedConnectionはserver IDを固定照合する（client/frame.rs::receive）ので、未調査のE005/ROIをSQL用のpublic raw経路として開かない。

### F33: input locatorはresultを閉じても使え、statement close後は拒否

`verification/source-lob-input-lifetime.json`はF25の2回execute/12writeを再度2freshで行い、prepared statementのclose直後、他statementを作る前に同じinput locatorへretrieveDataを試した。両runはHY001/-401で拒否し、その後の別statementのVALUES42/local closeは成功した。F25の直接write/readは各ResultSetを閉じた後でも成功しているため、inputの寿命をresultの寿命へ縮める根拠は無い。outputのF30/F31と分け、statement/descriptorという所有元を追う。別hold設定/transaction跨ぎの普遍的な失効条件を確定した意味ではない。

### F34: 境界の日時・63桁decimal・日本語CCSIDとBooleanを実機2freshで確認

`verification/source-typed-edges.json`。ISO date/timeとmaximum precision/scale63を明示し、定数SQLで年0001/9999のDATE、TIME24:00:00、TIMESTAMP(12)、TRUE/FALSE、GRAPHIC CCSID300、VARCHAR CCSID939、DECIMAL(63,31)を2freshで確認した。Sourceのpublic文字/数値一致だけでなく、RAMでmetadata/rowの生位置を検査し、hour24、timestampの全12桁fraction、Boolean F1/F0、CCSID300/939とdecimal寸法を確認した。TIMEのpublic文字も24を保持した。rootがSQLTime.timeToStringの末尾まで開くと、calendar由来hour0を入力hour24へ戻す補正があり、途中branchだけから00へ正規化されると判断してはいけない。

初回のcombined helperはstage2で原因未分類のまま失敗した（source-typed-edges-initial-incomplete.json）。instrumented single runでは、TIMESTAMP(string)を先に呼んでからTIMESTAMP(12)へCASTするqueryのfraction下6桁が0で、他の比較は一致した（source-typed-edges-constructor-shape.json）。queryを文字列からTIMESTAMP(12)への直接CASTへ変えた上記2freshでは全12桁が一致した。SQLの構築差をnative/Source clientの欠陥や暗黙補完として扱わず、失敗・1回観測と後続2freshを別に保持する。

### F35: RLEの符号化事実と展開先の安全境界

rootがactual DataStreamCompression.compressRLEInternal/decompressRLEInternalと呼出しoverloadを直読した。escape0x1bを二つ並べるとliteral escape、escape＋2byteの組＋u16 countはその組をcount回出す。Source compressorは同じ2byte組のrunが10byte以上ならrecord化し、countは最大65535。単一literal/escape/繰返しが混在する。F4のframe wrapper/採用閾値とは別の圧縮payloadの規則である。

`verification/source-rle-initial.json`は独立synthetic fixture4正常/3途中切れを2freshでactual void decoderへ渡し、非ゼロinput/output originでも期待byte列、途中切れの拒否を確認した。同decoderは展開先を6byte用意してliteral2byteだけを渡すと残4byteを0のままにしてエラーにしなかった。nativeは宣言展開長/実生成長・物理CP長・checked算術とwork/保持予算を照合し、Sourceの無制限再確保や未検査tailを安全契約へ移さない。old compression/variable-field/arrayは別形式で、RLE成功をその対応へ拡張しない。

### F36: 移行元のSQL機能索引とnative要件の境界

内部read-only棚卸しをrootが現物の該当分岐で確認した。移行元db-types.ts::SUPPORTED/db-decode.ts::decodeColumnは主要数値/文字/日時/inline LOBを変換し、DECFLOAT/ROWID/XMLは型名だけ、BINARY/VARBINARYも当該SUPPORTED外、ARRAYは変換分岐が無い。marker-encode.tsはstring/null由来の限定型で、FLOAT/LOBの入力producerを持たない。execute.ts::readOutputsはdecode失敗をundefinedへし、同executeは申告result数を保持しても最初のresult setだけを取得する。query.ts/lob.tsは行generatorと有界LOB materialization、明示freeを持つがLOB write producerは無い。insert.tsのcommittedRowsは成功確認済みbatch数でありtransaction commit callではない。これらは原典の正しさや新規nativeで維持すべきAPIを意味しない。

本workは新規native要件として、Binary型、入力LOB write/有界chunkと資源、transaction/取消、複数/部分結果・診断の境界も扱う。移行元に実装が無かった型やAPIを、旧互換の名目でnew nativeへalias/fallbackとして導入しない。未対応型の扱いと実装優先はdesignの明示matrixで決める。内部根拠: ../ts5250/packages/hostserver/src/db/{db-types.ts:68,db-decode.ts:121,marker-encode.ts:53,execute.ts:267,execute.ts:374,lob.ts:87,query.ts:310,insert.ts:143}。vendorの一次仕様はF2〜F35のactual ACSであり、この索引で代替しない。

### F37: 明示ack付きRPB/cursor終了とSQLCA追加照会を別経路2freshで確認

`verification/source-direct-readonly.json`。Sourceの高位Statement APIとは別に、actual request constructorと同会話sendAndReceiveをrootの独立helperから呼んだ。RPBはSource getUnusedIdの割当てを使い、create 0x1d00のack成功を確認してからprepare-describe/open/fetchで定数42を1行取得した。両runのfetchはclass0/RC0で、F19のclass2/701＋最終行という別条件と同一視しない。DBSQLResultSetDS 0x1f00の追加SQLCA照会はcode0/state00000、cursor close 0x180aとRPB delete 0x1d02も明示replyのclass0/RC0だった。新規JVM2回、local close成功、stderr空、exit0。RPB作成成功が未確認なら削除せず、通信不明時に別会話でcleanupする経路も無い。

これは定数statementの独立要求経路でありprepared-marker経路ではない。collectorの初期scope表記はhelperの実体をrootが読み直して訂正し、child metadataを追加/改変していない。Source高位APIがno-replyにしていた全操作についてack方式が普遍的と証明した意味でもない。native実装/実機成功は依然未実施である。

### F38: design入力を補う明示true-autocommit mode2の安全read-only確認

designの既定方針を検討した際、rootがactual JDPropertiesのTRUE_AUTO_COMMIT文字列`true autocommit`とConnectionImpl.setPropertiesのmode選択/getNewAutoCommitSupportを再度直読した。新規Source会話に同property=trueを明示した`verification/source-true-autocommit.json`は2freshともinternal mode2/getAutoCommit true、定数VALUES42の行/EOF、local closeが一致しexit0/stderr空だった。mode1からの自動fallbackや同会話での再実行は無い。mode2の設定とread-only利用の別経路追加であり、logged表rollback/transaction行復元/locatorのtransaction寿命/native SQL成功を証明しない。研究承認後、設計中の補足観測として追加した。

### F39: binary整数/floatのwire precisionはJDBC表示桁数の固定条件ではない

T3のdescriptor実装時、rootがactual DBDataFormat.getFieldSQLType/Length/Precision/Scale、SQLDataFactoryの該当case、SQLSmallint/Integer/Bigint/Real/Doubleのraw変換とBinaryConverterを開き直した。factoryはSmallint/Integerへscaleを渡すがprecisionを使わず、Bigintはprecision/scaleを渡さず、floatはlength4でReal/他でDoubleを選びprecisionを使わない。nativeはfloatの未知widthを推測でDoubleへせず4/8へ検査する。

`verification/source-numeric-metadata.json`はSourceの明示RPB create ack→定数7 CASTのprepare-describe→RPB delete ack/local closeを新JVM2回で確認した。queryの実execute/fetch、native SQL成功ではない。SQLType/length/precision/scaleは順にSMALLINT 500/2/4/0、INTEGER 496/4/9/0、BIGINT 492/8/19/0、REAL 480/4/24/0、DOUBLE 480/8/53/0、DECIMAL 484/5/9/3、NUMERIC 488/9/9/3で一致し、全CCSIDは0。descriptor位置/数値だけを保存し、raw/値/相関/RPBや実識別子はRAMだけ。

整数precisionを5/10/19、floatをprecision0と固定する未実装案は、この実機結果と原典に反するため採らない。binary数値はwire precisionを保持し、decimalの桁数制約として適用しない。整数のunscaled+scale保持はF29の情報欠落回避を維持する。Decimalのprecision1..63/scale/幅は別の有効条件。Source同様にmetadataを使わないことと、情報自体を捨てることを混同しない。全host/全metadata値を測定した意味ではない。

### F40: precision/scaleはsigned16、CCSIDはunsigned16であり別の型で保持する

rootがactual DBOriginalDataFormat/DBExtendedDataFormat/DBSuperExtendedDataFormatのgetFieldScale/getFieldPrecisionとBinaryConverter.byteArrayToShortを直読した。いずれもsigned shortとして返し、同じformatのgetFieldCCSIDだけはunsigned shortを使う。OriginalのgetFieldLengthもsigned16、Extended/Superの長さはsigned32 getterである。物理2/4byte幅と符号の意味を混ぜず、負長は後続parserで有効長へ正規化しない。

`verification/source-signed-metadata.json`は有効なcount1/record4/型497/field幅4のsynthetic formatをorigin7に置き、3形式のprecision -1/scale -2とsigned min/max、CCSID65535の違いをactual getterで2fresh確認した。actual SQLInteger scale=-2もsynthetic raw12345を除算せずgetBigDecimal/reencodeすることを確認。network無しであり、負metadataが実ホストから届く条件/意味やnative SQL成功は未確認。

初回helperはcoarse失敗で原因未分類のまま停止した（source-signed-metadata-initial-incomplete.json）。rootがSuperのsetFieldScale/Precisionはwriteせずlogだけのstubと確認し、計測をraw getter入力に限定した。その後のgetterのみ/count未検査fixtureは別にsource-signed-metadata-getters-only.jsonへ残し、上記最終2freshはcount/record/field幅も検査した。stride全域の新規検証とは主張せず、F14の別fixtureと区別する。

rootもT3 authorへ一度u16保持を指示していたが、この原典/別観測で破棄した。新nativeはsigned metadataをi16で保持してraw変換で算術をせず、Decimalの非負precision/scaleだけchecked変換して扱う。負の整数scaleを巨大な正のscaleへ変換したり、負のopaque値を0へ補完しない。

### F41: text/binary/inline LOBのprefix・paddingとBoolean aliasをpure2freshで確認

rootがactual SQLDataFactory、SQLChar/NChar/Graphic、SQLVarcharBase/LongVarchar/LongVargraphic、SQLBinary/CharForBitData/Varbinary、SQLBlob/Clob/DBClob、SQLBooleanのconstructor/raw/set/getterを開いた。型448/456はprefix2のbyte数、464/472は同prefix2の2byte unit数。404/408はprefix4のbyte数、412はprefix4の2byte unit数を使う。prefix4はSource signed int getterなので負長を有効値へ拡張しない。Field幅からprefix分を引いた領域がpayload上限で、Unicode scalar数とhost byte/UTF16 unitを混同しない。

`verification/source-text-binary-inline.json`はactual raw型へ独立synthetic fixtureをorigin3で渡した2freshで、network/native SQL無し。固定文字4case（37の40、1200の0020、300 GRAPHICのU3000=4040、930 mixed CHARのSI後40pad）、可変3case（1208日Aのprefix4byte、1200😀Aのprefix3×2byte、300日本のprefix2×2byte）、binary/inline5caseを確認した。固定文字のdecodeはpadを保持し、固定binaryの短inputは0padする。VARBINARYはprefix2byte長、BLOB/CLOBはprefix4byte長、DBCLOB1200はprefix3unitで6byteだった。

Sourceの短い可変文字はunused tailのsynthetic A5を残したがgetterは実prefix範囲しか読まなかった。SQLVarcharBaseのemitは未使用量>16の場合にだけ0で埋めるコードで、全unused領域の初期化を保証しない。nativeは論理payloadを切らず、field内未使用tailを0で初期化しfield外tailは保持する。decode時はtailを文字列へ含めず、その不正文字をpayloadの失敗へしない。Sourceの長さ超過時の切捨て経路は新APIへ取り込まず、事前拒否する。

Booleanのactual getterはF0だけfalse、他byteはtrue、emitはF0/F1だった。同じpure2freshで全256入力を通し、F0/F1以外の254byteがF1へなり原byteを失うことを確認した。nativeでF0/F1だけtyped成功、他InvalidValueとraw owner保持にする根拠は、この実測した情報欠落である。実ホストが不正Booleanを送ることを観測した意味ではない。

Source factoryはtranslateBinary=falseのCCSID65535についてCHAR/VARCHAR/LONGVARCHAR/CLOBをbit-data/Blobへ分ける。GRAPHIC65535の別扱いや未測定のmixed/SBCS graphicの意味を、全StrictCodec対応という理由だけで推測しない。T4のgraphic/DBCLOB入力は確認済み2byte codec系へ明示限定し、未対応の型/CCSID組合せは明示する。CCSID不明時のjob推測やstring/hex変換fallbackを作らない。

## 問いへの回答と残る検証境界

| 問い | 確認結果 / design入力 | 未確認 / 後続での扱い |
|---|---|---|
| Q1 | F1/F7/F16、既存Connection/Exchangeの所有と純粋層 | Database consumerは新規に設計/実装する |
| Q2 | F2/F8/F9/F19/F32/F37、属性/ID/ORS/markerと明示ack | 全host版/全attribute組合せは未確認、能力拒否を明示 |
| Q3 | F10/F18/F19/F27/F32/F37、prepare/open/fetch/終端/警告/追加SQLCA | 複数result/output markerの安全host fixture無し。通常所有loopbackで境界検証、実機未確認を維持 |
| Q4 | F10/F14/F28、4formatとrow/NULL/mappingの分離 | package SQLDA/array/variable形式を通常scalarへ誤適用しない |
| Q5 | F12/F13/F14/F22/F23/F29/F34、主要scalar/codec/精度/欠落 | 全CCSID/全型は未測定。対応matrixと明示unsupportedをdesignで確定 |
| Q6 | F11/F15/F17/F20/F24/F25/F30/F31/F33、read/input writeと寿命 | output writeは拒否、mixed CLOB任意位置write/transaction跨ぎは未確認 |
| Q7 | F5/F6/F21/F26、要求経路と実際の一時表/取消結果 | logged表rollback、true-auto mode2のread-onlyはF38で追加確認。logged表への効果/純SQL中断は未確認。cancel ack≠中断を契約化 |
| Q8 | F3/F4/F19/F28/F35、plain/RLEと厳密長/相関の入力 | old/VLF/array圧縮は未対応候補、stream-fetchの通常化禁止 |
| Q9 | F12以降のreceipt、pure2fresh/高位API/direct要求/認証後RAM tap | raw/実値/実識別子非保存、native SQL成功は本調査で主張しない |
| Q10 | F1/F7/F16/F36とA1〜A11、既存owner/旧機能索引 | native module/API/共有数値ownerは次design/architectureで決める |
| Q11 | 両OS/Node無し既存基盤とA7/A10、pure/loopback/liveの分離 | 新SQL通常/意味変異/両OS/liveは実装後。Windows GUI保留は別workで維持 |

## 影響範囲

pure database codec/値、client内部Database handoff/消費owner、strict codec/秘密・予算の参照元、phase/errorと対の検証probe、通常/実機検証資産と公開reference。SQL/Connection以外の既存domainへ不用意な能力や認可入口を足さない。

## 実現性 / リスク

主要な要求/返信・値・LOB・資源/transaction/取消の設計入力はF1〜F37で確認した。未確認事項は上表の範囲に限定して残し、設計上の明示unsupported/unknownと実装後の通常・安全実機検証へ渡す。調査をnative SQL実装成功やlogged表rollback/純SQL中断の証明へ拡張しない。CFRの構造化失敗はbytecode/別観測へ戻った。実機はroot専管、秘密envを読まず明示process入力、Source生wire/実値はRAM以外へ保存しない。programのGUI保留は維持し、通常desktopを確認したら同workへ戻る。

## 実装アンカー（現物の索引、設計ではない）

- A1: `src/handshake/mod.rs::Service::Database`、`client/mod.rs::Client::{prepare,connect}`、`client/bootstrap.rs::connect` — 認証済み接続までの既存owner
- A2: `client/connection.rs::Connection::{metadata,authenticated_version,into_command_parts,close}`、`FramedConnection`/`Exchange` — private I/Oと明示handoff/完了。Database handoffは未実装
- A3: `client/config.rs::Deadline`、`client/error.rs::{Delivery,Phase,ClientError}`、`client/frame.rs::Budget` — 汎用期限/固定分類とexchange境界。SQL phase/意味errorは未実装
- A4: `crates/ebcdic/src/strict.rs::StrictCodec`、`hostserver/src/secret.rs::SecretBytes` — pure strict変換/消去owner。容量の先課金はcaller責務
- A5: `program/values.rs::{Value,ValueType,Decimal}`、`program/limits.rs::{ProgramLimits,Budget}` — 現在はProgram所属。SQLへ直接同一視せず共有核の正しいownerをdesignで決める
- A6: `hostserver/src/wire.rs::{Header,FrameView}` — 共通header/LL-CP view。SQL template/圧縮/bodyの解釈を確認してから消費する
- A7: `client/connection.rs`のexchange/counter/cap/drop/wrong-service試験、`client_auth.rs`、`strict_allocation.rs` — 既存通常回帰の索引。各fileの具体行は内部棚卸しをrootが確認して後段tasksへ絞る
- A8: actual ACS `DBBaseRequestDS/DBSQLRequestDS/DBBaseReplyDS/DBReplyRequestedDS/DBReplySQLCA` — F2〜F4の一次根拠。scratchはリポジトリ外で、source表現は移さない
- A9: actual `AS400JDBCConnectionImpl::{setProperties,setServerAttributes,sendAndReceive,cancel}`、`JDTransactionManager`、statement/result/LOBのImpl — F5〜F35の該当methodを直読した索引。全class全branchの読了を主張しない
- A10: `examples/support/mod.rs::{phase_name,maximum_failure}`、`scripts/hostserver_program/contract.py`と語彙sync試験 — common Phase/Errorを変える場合の対資産。SQL追加を他probeへ未同期にしない
- A11: database codec/client/資源/typed result/SQL probe — 既存実装は存在しない（F1/F36の探索範囲）。新設先/責務はdesign/architectureで確定し、tasksで具体パスへ割り当てる

## 実装時の注意

既存CommandのOperationGuard/RC再利用表をSQL規則へ転用しない。型/CCSID/LOB/transactionの詳細を原典・安全実機で確定する。RLE request bitmapとreply圧縮、variable/old圧縮は別の条件。rawとtyped・host RCとSQLCA・closeとremote完了を分け、未知を成功で埋めない。

## designへの申し送り

上表の確認済み事実を前提にdesignへ進み、対応型/機能matrix、資源/予算/取消とerror ownerを選ぶ。未確認の効果を保証へ混ぜず、通常所有loopbackで状態を検査し、安全実機で再確認できる範囲を実装後に実施する。UIは本workの対象外。programの保留GUIは解除後に再開し、完了へ偽装しない。

### F42: ISO日時とtimestamp精度0..12のraw形をSource pure2freshで再確認

rootがactual SQLDate/SQLTime/SQLTimestampのconvertFromRawBytes/convertToRawBytes、SQLTime.timeToStringのhour24補正、SQLTimestamp.buildString/getScaleを再直読した。DATE ISOはyear/month/dayの固定10位置、TIME出力はHH.mm.ssの8位置、TIMESTAMP出力はYYYY-MM-DD-HH.mm.ssに精度>0時だけdot＋fractionを続ける。timestamp精度0の幅は19、1..12は20＋精度であり、20byteを精度0の通常形へ追加しない。Source getterはwidth20をscale0へ丸めるが、nativeは宣言精度と物理幅の対応を厳密に検査する。数字low nibbleだけを拾うSourceの緩い入力受理はnativeへ写さない。

`verification/source-temporal-boundaries.json`。own helperのsynthetic origin3でDATEの0001/9999/2000 leap日3例、TIMEの00/23:59:59/24時3例、TIMESTAMP精度0..12の13例をactual bundled Sourceへ通し、raw再出力、getScale、picosとhour24のcomponentを比較した。2fresh JVMとも全比較成功、network無し。Source primary別経路は既存F34の実ホストDATE境界/TIME24/TIMESTAMP12。今回のpure sweepで実機全精度/全日付/不正日時拒否の成功を主張しない。

nativeはtimezone/calendar変換を使わず、明示のISO componentとfraction桁数を保持する。wire変換に必要なCCSIDはcallerが明示する変換設定で、DATE/TIMEのformat/codecをscalar classだけから推測しない。scopeはASCII digits/punctuationが1byteで表せるstrict codec＋ISO固定幅とし、UTF16/純DBCSの拡張幅や非ISO形式は未対応。後続database openのISO属性設定と別に結線する。

### F43: hour24の非0境界と不正日付は実機でMappingErrorになった

root own Source helperの定数VALUESのみを2freshで実行した（true autocommit、ISO date/time、bounded process/socket、専用名のホストobject作成無し）。`verification/source-temporal-host-boundaries.json`。DATE/TIME/TIMESTAMPのrow indicatorを確認してから、indicator0だけJDServerRow.getSQLDataでlazy raw変換を明示実行し、hour/picosはRAM内比較へ限定した。

| 固定case | 観測indicator | 結果 |
|---|---|---|
| TIME24:00:00 | 0 | raw hour24を保持 |
| TIME24:00:01 | -2 | MappingError |
| TIMESTAMP12 hour24＋1pico | -2 | MappingError |
| TIMESTAMP12 hour24＋second1 | -2 | MappingError |
| DATE1500-02-29 | -2 | MappingError |
| DATE0000-01-01 | -2 | MappingError |
| TIMESTAMP12 hour24＋全fraction0 | 0 | raw hour24を保持 |

両freshの7caseのindicator vectorとhour保持は一致した。不正値もquery自体は1rowを返すため、execute成功やrow存在を正常日時の証拠にしない。warning chainは当helperで測定しておらず、F27の別観測から今回の診断数/SQLSTATEを補完しない。nativeはhour24のminute/second/fractionを0限定、Gregorian無効日とyear0をInvalidValueにし、実受信のindicator-2はT6/02でNULLと分ける。Source pure F42が不正hour24 fractionまでraw roundtripしたこととホストの受理条件を混同しない。

初稿helperはlazy翻訳前のSQLData componentを読んで全0を観測し、indicatorも見ないままrow存在をacceptedと名付けた。`source-temporal-host-initial-lazy.json`へ弱いfixtureとして別保存し、正常値判定に一切使わない。rootがJDServerRow.getSQLData/isNullの原典を開き、lazy変換と-1/-2を同じnullへ写す挙動を確認してから上記のfixtureへ訂正した。初稿acceptedは正常値の意味ではなく、誤った解釈を破棄した。

### F44: row indicatorは-1/-2だけが特別で、0以外の一般値を拒否しない

rootがactual DBExtendedData.getIndicator、JDServerRow.isNull/isDataMappingError/getSQLDataを直読した。getterはsigned16を保持し、isNullは-1/-2だけtrue、isDataMappingErrorは-2だけtrue、non-array scalarのgetSQLDataのraw変換には一般indicatorを0へ限定する分岐が無い。入力markerの-5/default・-7/unassignedをoutput rowへ意味付けする分岐も無い。

`verification/source-row-indicators.json`。own independent synthetic origin7、1row/1column/indicator幅2/row幅4のheaderを検査し、actual DBExtendedData overlay/getterとJDServerRow両predicateへ全65,536bit patternを2fresh JVMで通した。各runでgetter全signed値一致、Source null predicate2件・mapping predicate1件・non-null65,534件が一致した。実ホストの非0一般indicator出力は未確認で、全値のhost意味を測定したものではない。既存F27/F43の実機0/-2とF9のNULLを別のhost観測とする。

T6のnativeはspan/column/capを先に検査した後、-1をNull、-2をMappingError、それ以外をknown decode/Unsupportedへ分岐する。元signed indicatorをexplicit accessorで保持し0へ補完せず、-5/-7をoutputから入力操作へ変換しない。rootの「0/-1/-2以外は不正として拒否」案は原典に反するので実装前に撤回した。

### F45: SQL固定部40byteは共通header20＋SQL template20である

02着手前にrootがactual DBBaseRequestDS.initialize/lock/unlock/write、DBSQLRequestDS constructor、DBBaseReplyDS.parse/getters、DBReplyRequestedDSを再直読した。要求はtemplate-length fieldを20としparameter開始offset40、返信も共通20＋SQL固有20でCP開始40。親F2/F3は正しいがarchitecture C3の「40byte template」という語は誤解を招くため訂正する。40byteを共通headerの後へ足して60byte固定部にしてはならない。

`verification/source-fixed-header.json`。own synthetic helperでactual empty DBSQLRequestDSを書き出す経路と、独立40byte replyをactual parse/getterへ渡す経路を2fresh JVMで確認した。empty request総長40/template-length20/CPcount0、request bitmap/RPB三位置/based-on ORS/descriptor、reply template-length20/error class offset34/signed RC36が一致した。reply offset30はgetReturnDataFunctionIdが読む位置であり、result数と推定しない。getterのsynthetic値はhostのecho規則を証明せず、nonce/correlationのネットワーク確認でもない。

Source同梱コード/コメントは移さず、構造/定数/byte位置だけを持ち帰る。既存wire::Header/FrameViewの共通20byte契約を使い、SQLの追加20byteを新moduleで解釈する。

### F46: request ORS bitmapはu32で、reply圧縮方式はheader bitだけでは決まらない

T1の未実装案の「20..28のgapをu64 bitmapにする」に対し、rootがactual DBBaseRequestDSのfield/initialize/addOperationResultBitmap/removeOperationResultBitmap/writeとDBSQLRequestDS/Attributes/RPB/Descriptorの該当setterを再確認した。bitmapはJava int/set32bitのoffset20..24だけ。24..28に64bit bitmapの下半分という根拠は無い。`verification/source-request-word.json`はindependent word24 sentinelを置きactual bitmap更新/write/getterを2freshで通し、20のu32 OR更新と24の不変を確認した。word24自体の意味/全classでの使用有無を証明したものではない。nativeは未解明request reserved bytesを0初期化し、u64意味を作らない。

actual DBBaseReplyDS.parse(dataCompression)はword20 bit0をVLF、word24 highbitをdataCompressedと読む。oldはcompressedかつnegotiated dataCompression==1、RLEはcompressedかつ同mode==14386(0x3832)。header内にold/RLEを単独で選別する別の既知bitがあるとは言えない。RLE wrapper CPや長さも検査するが、header flagだけで圧縮方式を推測しない。T1ではcompressed/VLFをUnsupportedで拒否し、T5で明示のmodeとRLEを結線する。liveの未確認方式を対応済みとしない。

### F47: 属性set/retrieveの幅・基点をSource pure/実機2freshで確認

rootがactual DBSQLAttributesDSの各setter、DBBaseRequestDSのaddParameter(fixed)、DBBaseReplyDS.parseのCP3804、DBReplyServerAttributesの全getter、ConnectionImpl.setServerAttributesの設定/返信採用部分、JDTransactionManagerのmapLevelToCommitMode/getCommitModeを直読した。原典表現は移さず、pure helperと別のread-only retrieve helperを各2freshで実行した。

- 要求はset1f80/retrieve1f81、RETURN_DATA80000000|SERVER_ATTRIBUTES01000000のORS81000000。retrieveはCP無し40byte。clientCCSID3801/u16、dateFormat3807/u16 ISO5、timeFormat3809/u16 ISO2、commitment380e/u16、extended3821/byte F1又はsuper F2、compression3823/u16はnone/RLE時とも0（old方式1は未対応）、autocommit3824/byte E8又はD5、support3825/u32、persistence3830/u16=1。trueauto advertisementは40000000。setterは能力有効化の実機ackを保証しない
- functional3803はCP payload14byte（CCSID37/u16＋37で符号化した10byte＋末尾2byte）。actual fixed setterは末尾2byteを設定しない。意味は未確認、nativeは0初期化する。Java製品の全support maskや既定値をnativeへ包括コピーしない
- commitmentのnative対応はNone0/ReadUncommitted2/ReadCommitted1/RepeatableRead3/Serializable4。Source内部CHG1/CS2とwire1/2は入替わる。JDBC isolation整数をそのまま送らない
- reply3804 payload先頭2byteはopaque、その後をS基点とする（CP開始+8）。S+0/2/4/6/8/10/12/14/16のparser option群はsigned16、+18translation byte、+19serverCCSID unsigned16、+21NLS signed16。+23language3、+26table10、+36library10、+46NLV4、+50functional10、+60RDB18、+78default library10、+88job26、+114schema signed16 byte長、+116schemaとunknown tail。pure origin7 fixtureでsigned値/unsigned CCSID/VRM7.5.0と別のfunctional suffix12/schema3byteを照合した（source-attributes-pure.json）
- actual VRM getterはfunctional raw位置1/3/5のlow nibble、機能levelはConnectionImplでdecode後substring6をparseIntし失敗を0にする。nativeは既知文法/codecを厳密検査し、壊れ値をnibble/0で正常化しない。クライアント要求の数字＋右spaceと返信functionalの4桁数字を区別し、能力をVRMだけから推測しない
- read-only retrieveの実機2freshは各1接続・明示資格情報/env・GUI off・supplied profile・thread off・login/read10秒・process75秒、object作成なし。各runでSrecord116byte/schemaLen0、functional10ASCII文字＋4桁suffix、feature>=5、job26、dateISO5/timeISO2とlocal closeを確認した。**payload先頭2byteはserverCCSIDと一致しなかった**。prefixをCCSIDと断定する案は破棄し、意味未確認のopaqueとして保持する（source-attributes-retrieve.json）

native対応形はS最低116byteとnonnegative schemaLenの範囲を先に検査し、未知尾部/CP順序/重複を保持する。旧short114byte形の到来と意味は未確認であり0補完しない。native client・SQL実行・全host版・transaction復元の成功を当観測から主張しない。

### F48: operation別CPとSQL textのhost byte境界をSource pure2freshで確認

rootはactual DBSQLRequestDS/DBSQLRPBDS/DBSQLDescriptorDSの全setter、DBBaseRequestDS.addParameterの短/拡張stringとoverlay経路、DBSQLResultSetDS/JDErrorの追加SQLCA、Statement/PreparedStatementのprepare/marker要求とopen、JDCursor.getOpenAttributes、JDServerRowCache.fetch、JDTransactionManagerのcommit/rollback、ConnectionImpl.cancelを直読した。SourceのSQL tokenizerやgetter fallbackをnativeへ持ち込まない。

- SQL textはshort CP3807（CCSID u16＋host byte長u16＋encoded bytes）、extended CP3831（CCSID u16＋host byte長u32＋encoded bytes）。actual Sourceの上限はshort65535/extended2097152 **host bytes**。UTF8の日本語/非BMPでUTF16/code point数と区別し、65535byteの日本語はshort成功、65538byteはshort拒否、65536byteと2097152byteはextended成功、2097153byteは拒否だった。nativeはこの上限と自分のSqlUtf8/SqlHost/Frame/Retained/work capの両方を適用し、Source最大値をnative既定にしない
- request内のstmt name3806/cursor380b/job3826もshort string形。jobのSource26文字を37で符号化した場合は26host byte＋4prefixでpayload30byte。nativeは名前をSQL識別子解析/case fold/trimで作り直さず、jobもremote tokenと別のopaque wire入力にする
- statement type CP3812/u16のSource分類はOther1/Select2/Call3、Undetermined0/Connect6は別。nativeはcaller申告のChange1/Query2/Call3だけを使い、0/6/その他のwire分類はUnsupportedとする。SQL本文をtokenizeしてkind推測やSet/Connection fallbackをしない。commit/rollbackは独立functionへ送る
- RPB create/create-based/delete/change/resetは1d00..1d04。create-basedは**CP3800/u16のbased-on RPB**であり、common template+32のbased-on ORSとは異なる。header RPBidは28/30/34に同じ値、32は0のままという独立fixtureで確認した
- Descriptor change1e00/delete1e01。marker format original CP3801、extended CP381eはoverlay raw bytesのみで余分なCCSID/string prefixを付けない。ゼロfield Source formatのpayload8/16byteとdescriptor header+36をpure確認した。super/SQLDAをこの2形式に混ぜない
- SQL operations: prepare-describe1803、describe1801/marker1802、open-describe1804/execute1805、fetch180b、cursor close180a、commit1807/rollback1808、cancel1818。statement text/prepare option3808 byte/open attrs3809 byte/scroll380d u16/block380c int/hold380f byte/reuse3810 byteはoperation-local。fetch Next0のscroll payloadは2byte、Relative7はu16＋signed row intの6byte（pure確認）。nativeの通常consumerはforward-onlyで、未対応scroll/VLFを黙って通常fetchへ落とさない
- Source prepare基本ORS8a000000、prepared markerは00800000を追加。execute/open基本82000000、cursor attrsは00008000、data format08000000/result data04000000/SQLCA02000000。Source cache fetchは84000000、F37の独立helperは86000000でSQLCAも求めた。nativeは必要bitsを明示し、無条件にSource全optionを広告しない。open read-only/block可能なSource値80はCall/null/条件付きSelectで用い、別のSource open値F0をBooleanと誤解しない
- JDCursorのactual定数はclose reuse NO=F0/YES=F1/RESULT_SET=F2、OPEN_READONLY=80/OPEN_ALL=F0。Statement.getMoreResultsはF2で現resultをcloseしてから次のopen-describe1804へ進む。三つのclose reuse payloadをpure2freshで確認したが、F37の明示close ackはF0だけでF1/F2全host版のack/lifecycleを保証しない
- PreparedStatement.changeDescriptor/deleteはRPBにstatement id、descriptorをheader+36へ別指定する。commonExecuteBeforeはmarker descriptorを+36へ設定し、raw marker data original3811/extended381fの後にblock indicator3814/u16=0を付ける。Source pure2freshでRPB7/descriptor11の別値、original14/extended20byteのゼロcolumn row payloadとblock0を確認した。payload framingの事実でありゼロcolumn rowの実ホスト有効性を保証しない
- Source open1804のCLOSE_CURSORS_AT_COMMITはresultSetHoldability CP3830/byte D5。transaction hold CP380f/byte0とは別で、属性のlocator persistence3830/u16とも異なる。普通のopen-describe1804はblocking380cを要求せず、Sourceのblockingはprefetch180e/fetch180b側。prepareの通常CP順はtext→kind→prepareOption、named RPBはstmt3806→cursor380bを指定する。pure setter/writeと実行側branchをrootが再確認した
- 追加SQLCAは**DBSQLResultSetDS function1f00/server E004/CP無し40byte**。SQLState照会はORS82000000、message ID/first text付きe2000000、second text付きf2000000。Command service E008の診断要求と混同しない。delete result-set1f01も同classにあるが、その全host版の明示ackは未確認
- actual JDTransactionManager.commitはORS82000000、rollbackは80000000、ConnectionImpl.cancelも80000000。ackを求める点は共通でもSQLCA要求bitの有無は同じではない。nativeが理由なくrollback/cancelへSQLCA bitを加える初稿をroot最終照合で訂正する
- cancelはConnectionImplがtarget job名を3826へ入れる別control接続で、引数statement idを対象指定として送らない。Source ConnectionImpl.id_はint fieldの既定0で、通常のbootstrap/transaction/cancelはstatementのRPB idとは別である。nativeの高位ticket/認可/実送信は05へ残す

`verification/source-operation-builders.json`は新規JVM2回・network無し。byte境界、RPB基点、descriptor8/16、scroll2/6、job26/payload30、hold0、追加SQLCA40byteをactual setters/writeに独立fixtureで照合した。F19の高位prepared実wireとF37の別経路2fresh（RPB作成/cursor close/RPB deleteの明示ack、定数1row、追加SQLCA）を別証拠として使い、pure bytesの成功をnative実行へ広げない。

### F49: SQLCAとmessageの有界解釈はpayload基点と欠落を分ける

rootはactual `DBReplySQLCA` 全getter、`DBBaseReplyDS.parse` のCP3801/2/3/7、`JDError.getReason` と `AS400JDBCStatement.commonExecute` のSQLCA列/主data/警告併存を再直読した。Source表現は転記せず、独立fixtureとgetterで次を照合した。

- SQLCAの基点はLL/CPの後のpayload。SQLCodeは+12 signed32、ERRMLは+16 signed16、ERRMCは+18からそのbyte長、ERRPは+88の8byte、ERRD1..6は+96..116の各signed32、WARN5は+124のraw byte、SQLSTATEは+131の5byteをserver converterで解釈する。全参照fieldを覆う最小payloadは136byte。+6のbit1もSource getterが見るが他のeyecatcher bitの意味は未確認。ERRP getterにはinclusive CP長と絶対offsetを比べる処理があり、独立fixtureをorigin7から181へ移すと存在する8byteが空文字になることを2freshで確認した。情報喪失なのでnativeは追従せずpayload相対+88..96を保持する
- Source constructorへ渡るlengthはpayload長ではなくCP inclusive長であり、getterの `length<=6` はempty payloadだけを指す。その場合ERRD0/空文字/SQLSTATE null等が合成される一方、SQLCode getterには空判定が無く隣接CPを読み得る。nativeは欠落を0/code成功としない。非empty短形1..135の意味は未確認で、typed full getterを開かないUnsupportedShortとして元rawを保持する
- fullは136以上と未知tailを保持。ERRMLの負値とchecked18+lenのpayload外spanを拒否する。Source getterに最大70を検査する処理は無く、標準field間の重なりや拡張版の普遍的上限は今回未確認なので、70byte制限やSQLCABC固定等号を類推で足さない。payload+8のwordは観測上136だが、拡張長の規則は未確認
- reply3801はempty又はCCSID u16＋残り全encoded message ID。3802/3803はempty又はCCSID u16＋opaque2byte＋残り全encoded text。Sourceはその2byteを長さ検査に使わないことを独立sentinelで確認した。nativeは長さと決めず保存する。emptyをSourceの文字列「0」へ置換せずNoDataにする
- SQLCA列は複数を保存する。host class/signed RCとSQLCode/SQLSTATE/ERRD、message、主row/formatを別に保持し、SQLSTATE内容や外部文字列は暗黙format/causeへ出さない。SQLSTATEの明示変換はexact5 ASCII英大文字/数字だけをtypedとして認め、警告/EOF/実行成功の判断はconsumerへ残す

`verification/source-diagnostic-layout-pure.json`は新規JVM2回、nonzero origins7/181、signed数値・ERRML・state converter・WARN5・empty跨ぎ・空message sentinel・SQLCA重複・text opaque prefixを独立入力で照合した。`verification/source-diagnostic-layout-live.json`は新規Source接続2回、認証後のRAM-only同stream tapでread-only定数正常/定数演算mapping警告/構文エラーの別経路を観測し、後続VALUES42/local closeも成功した。全観測SQLCAはpayload136、内部word136、ERRMLは20/48/8/58byteだった。raw/text/identifier/digestは保存していない。socket login/read10秒・process90秒で、途中異常なら追加runを始めないcollector。Cargo/通常テスト/GUIとの同時実行無し。処理時間やnative実行/全host版を確認したという意味ではない。

### F50: RLE閾値・logical count・符号化境界をT5前に再照合する

rootはactual `DataStreamCompression` の全compress/decompress overloadと内部手順、`DBBaseRequestDS` のbitmap/parameter/writeを再直読し、CFRのunstructured表示をactual bytecode `write` へ戻って照合した。compressed write後のbranch335がplain writeを飛ばすことを確認し、source表現は取り込まない。`DBBaseReplyDS.parse` のexpanded生成とheadercopyも再照合した。

- escape1bは1b1bでliteral。pair recordは1b/先頭byte/次byte/u16BE countでcount×2byte。Source compressorはrun8byteをliteral候補、10byteからrecordにしcount65535で区切る。pair65536はffff record＋literal pairになる。Source array encoderのnullは「圧縮しても得にならない」で、plain byte列の不正を意味しない
- Source decoderはcount0のno-op、pairの次byteが1bのrecordを受け付ける。firstbyte1bはescape recordへ分岐する。nativeのpure count/decodeでもchecked生成長と全入力のworkを計上し、zero countだけで宣言未達を成功にしない。empty codec入力はnativeの有界pure契約として扱い、Source reply empty wrapper成功へ拡張しない
- requestは元frame長>1064、candidate positive、元payload（先頭40byteを除く）から512byte以上かつinteger節約率10%以上で使う。wrapper10byteの追加を引いた後の節約率に変えるとSourceと異なる。採用時CP3832のLL=compressed+10、元payload長u32は+46、圧縮dataは+50。先頭4byteだけ物理長に変え、+4..40はコピーする
- request ORS bit00080000はcompressedのときだけ。Source compress()のboolとbit setterは別で、plain時は要求bitを除去する。reply要求bit00040000は独立して保持する。requestのtemplate+38はlogical CP数のままで、physical wrapperの1へ書き換えない。reply+38はRCの一部でありlogical countではない
- replyのword20 bit0(VLF)、word24 highbit(dataCompressed)、explicit dataCompression14386(RLE)/1(old)の区別はF46と同じ。Source expanded生成はlengthだけ更新しheader+4..40をコピーするためcompression bitも残る。nativeは元physical rawとexpanded logical rawを別に保持し、既に展開したheaderを再度圧縮入力と推測しない。独立valid reply fixtureでもexpanded総長46への更新とunknown/compression bits・signed RCの保持を2freshで確認した。宣言payload0のwrapperはSource実parseが拒否することも2freshで確認したため、native replyもInvalidLengthにし、pure codecのzero outputと分ける。old/VLFはUnsupportedのまま

`verification/source-rle-boundaries.json`はnetwork無し新規JVM2回。threshold1064/1065、savings511/512、512/5120=10%と512/5121=9%、明示plainの7caseを独立生成し、Source candidateとactual writeの採否を照合した。全case write/flush各1、logicalCP2/圧縮時physicalCP1、word24 sentinel/独立reply要求bitを確認。run10/count65535分割、zero count/第2pair byteescapeも独立literal oracleで確認した。F35のunderfill0補完と3途中切れを別に保持し、native strict lengthの成功や圧縮実ホスト/性能の証拠へ読み替えない。

### F51: 原典クライアントのRLE要求と返信をread-only実機で確認する

rootはactual `AS400JDBCConnectionImpl.sendAndReceive` とsetServerAttributesのcompression選択を直読した。Sourceはdata compressionを有効にしVRM条件を満たすとlocal mode14386を選び、属性compression option0を送り、会話のrequestに00080000/00040000両bitとcompress boolを設定する。これはmode設定だけでremote成功を約束する処理ではないため、実際のwireを別に観測した。

`verification/source-rle-wire-live.json`は新規Source接続2fresh、data compression true/VLF false/prefetch false/extended dynamic false、fetch size1。4000個の定数ASCII文字をSQL literalとして返すread-only queryを実行し、認証・属性処理後だけ同streamのRAM tapでwireを記録した。各runはconfigured mode14386、RLE要求1/返信1を確認し、compressed flag又は要求bit、唯一wrapper LL/CP3832、正の宣言長<=1MiBを検査した。結果4000文字の完全一致と終端、後続VALUES42、local closeが成功、stderr空/exit0だった。raw/SQL本文/host識別子/digestは保存していない。socket login/read10秒、process90秒、途中異常時の別cleanup接続/反復無し。Cargo/通常test/GUIとの並行測定無しで、通信時間/圧縮性能を測った証拠ではない。

初稿2freshも両方向RLE1/結果一致だったが、helperのString.lengthを示す項目名がliteral_result_bytesでwire byte長と紛らわしかった。`source-rle-wire-initial-units.json`へ初稿を保持し、helperの項目名をliteral_result_charsへ訂正して最終2freshを再取得した。4000はJava UTF16単位の長さで、全charがASCIIであることも検査した。host encoded rowのbyte長やframe長を4000と主張しない。native RLE codec/client、全host版、TLS、GUIの成功へ読み替えない。

### F52: 3形式のfield/nameと補助labelの基点・符号・情報欠落を確認する

rootはactual `DBOriginalDataFormat`/`DBExtendedDataFormat`/`DBSuperExtendedDataFormat` 全getter/setter、`SQLDataFactory.newData` のnative型switch、`JDServerRow` のoffset/nullable/direction/converter利用を再直読した。names/labelsのアンカー不足から追加で `DBExtendedColumnDescriptors` → `DBColumnDescriptorsDataFormat` をscratchへ展開し全classを読んだ。Source表現は取り込まない。

- Originalは8＋54N、count/record幅は+4/+6 signed16。Extendedは16＋64N、Superは16＋48Nでcount+4/record+12 signed32。field typeはpayload+10/+18の16bits、widthは+12 signed16又は+20 signed32、scale/precisionはi16、fieldCCSIDだけu16。field位置はi×stride加算。原典はfield先頭description wordをsetterで54/64へ書くがgetterでは歩幅判定に使わない。nativeはopaque wordを保持し固定family strideで全spanを検査し、0を空field数へ変換しない
- SQL type低bitがnullable、baseはfffe mask。row offsetはfull physical widthの累積。方向はmarkerに限りF0 input/F1 output/F2両方で、未知byteをinputへしない。列側は同byteをopaque保持。Ext/Superのlocator hintは+33 signed32、maxは+42 signed32で、remote能力ではない。arrayはSuper+37word bit30、XML subtypeはbit27。array flagを通常scalar offsetの根拠にしない
- Originalのname length/nameCCSID/textは+28 i16/+30 i16/+32（最大30byte）、Extendedは+46/+48/+50（最大30byte）。NameのCCSIDはfieldCCSIDと符号が異なる。Superのfield相対offset/長さは+48/+52 signed32、field基点16＋i×48からvariable regionへ進み、LLCP3840 name/3841 UDTはCCSID i16＋textを持つ。未知/重複nested CPも保持する
- Source SuperのgetFieldNameLengthはmatched3840ではなく先頭nested CPのLL−8を使う。独立fixtureでunknown9byte→name10byteの順へ変えると正しいABがAへ欠けた。nativeはこの情報喪失をコピーせず、各matched CP自身の長さを使う。Super getLength/settersの多くはstubなので0をpayload長として使わない。input descriptorはSource changeDescriptor同様に新たなOriginal/Extended形式へ起こし、受信Super rawをそのまま送らない
- reply CP3811補助column情報はcount i32＋opaque header10byte＋16byte/column。列ordinalはSource1-based。record+4のsigned offsetはouter CP先頭基点で、payload viewなら6をchecked減算する。record+8のsigned lengthでnested regionを限定する。bitmap/updateable/searchable等のraw bytesをboolへ丸めない。nested3900 base-column/3901 table/3904 schemaはserver converter、3902 labelはCCSID i16＋textで−1をserver/job CCSIDへ明示解決する。Sourceは重複labelをlast-winsにするがnativeは両方のrangeを保持する
- Source connection.getConverterは0/1/65535/−1をserver converterへ解決する。fieldの65535は先にbit-data分類する（CHAR→Binary、VARCHAR/LONG→Varbinary、CLOB→Blob）。Graphic65535は2byte prefix単位を1byteへ変えず本workではUnsupported。name経由のaliasesとlabelの−1特例は文脈ごとに分け、未知CCSIDを既定化しない。numericのrawCCSIDはopaque、temporal等のeffective converterは明示server contextと別保持する
- 通常formatのreply CPはcolumn Original3805/Extended380c/Super3812、marker Original3808/Extended380d/Super3813。補助column3811、package380bはSQLDA/package、3901はvariable DATAでありformatへ誤dispatchしない。
- Superの可変metadataは、2columnの完全同一name region、片側が他方のnested suffixへ重なるregion、固定record末尾の未使用8byteに置かれた空name CPのいずれもSource getterが受理することを独立fixtureの2freshで確認した。nativeのimmutable bounded viewもこれらを許し、可変regionの相互非重複・固定table外という追加制約を作らない。signed offset/lengthの親payload内checked spanと各declared regionの完全LLCP境界を検査し、共有bytesでもlogical参照ごとのindex/MetadataFields/walkは課金する。これはmetadata pointerの事実で、row DATAの累積offsetをaliasさせる判断ではない
- Super headerの+8 dateFormat/+9 timeFormat/+10 dateSeparator/+11 timeSeparatorはsigned byteで、5/2/−1/−128を2freshで確認した。raw値を捨てず、未指定をISOへ補完しない
- SourceはgetMoreResultsでCALL resultへCSRS flagをlocal設定した場合だけSuper date/time headerを設定へ使う。通常headerのbyteを全queryのISO宣言へ読み替えない。nativeのISO-only契約を明示contextにし、headerのraw date/time bytesも保持して03のCALL consumerが未対応形式を拒否できるようにする。空CPはNoData、正しいheaderのcount0、CP不在を区別し、欠落token/strideを0で合成しない

`verification/source-format-boundaries.json`は新規JVM2回、origin7、3形式/2fieldのsigned record/width、CCSID符号差、方向bytes、description word非使用、Super field相対nested/unknown先行のname欠落、共有・部分重複・固定record内の可変name region、signed temporal header、array/XML bits、CP相対の補助offset、label−1/serverと重複last-winsを独立入力で照合した。Source private pure getterの事実であり、全host発行形式/negative metadata/array/XML/nativeSQLの実機合格ではない。F14/F39/F40の別観測と区別する。


### F53: 実機が返すExtended/Superの列名・型・input markerをprepareだけで確認する

rootは原典DBBaseReplyDSの6形式CP dispatchとAS400JDBCPreparedStatementImpl.commonPrepareBeforeを再直読し、read-onlyの独立derived-table queryをprepareした。実機のformat mode F1（Extended）/F2（Super）をそれぞれ新規Source接続・自分で作成したRPBで検証し、各条件2freshを取得した。原典のclassが要求familyと一致し、4columnの合成alias、INTEGER/DATE/TIME/TIMESTAMP型、INTEGER4byte/ISO DATE10byte/TIME8byte、1markerのINTEGER型とinput F0を確認した。実際の日時値はfetchも保存もしていない。今回のprepareには補助column CPが無く、そのlive挙動は未確認のままF52のpure証拠と分ける。Original形式、output/inout marker、CALL temporal headerのlive合格へ広げない。

最初のhelperはprepare bitmap8a000000を使い、marker要求00800000を付け忘れてmarker不在を検証失敗にした。初稿はsource-format-live-initial-request-bitmap.jsonへ保持し、その接続内でRPB削除ackとlocal closeを確認した。actual commonPrepareBeforeの追加bitを開き直し、helperを8a800000へ直して最終4caseを別の新規接続で取得した。初稿を製品やhostの不具合・最終成功件数に混ぜない。

verification/source-format-live.jsonの全4caseはprepare reply成功、所有RPB削除reply成功、local close成功、stderr空/exit0。socket login/read10秒・process90秒、異常時は自動反復/別cleanup接続を開始せず、今回の初稿も停止後に原因を調べて修正した。資格情報/raw/SQL本文/host識別子/digestは記録しない。CargoやGUIを並行測定しておらず、性能値ではない。Sourceのwire契約の観測でありnative SQL接続・全migration・remote job終了ackの証拠にはしない。


### F54: Original/Extended rowのsigned header・indicator全表・paddingを確認する

rootはactual DBOriginalData/DBExtendedDataの全class、JDServerRow.initialize/setServerData/setRowIndex/getSQLData/isNull/isDataMappingErrorとDBBaseReplyDS.parseのdispatch/compression分岐を再直読した。F10の初期記述にあったunsigned count/dimensionsの事実主張をsigned getterへ訂正した。判断はF52/F54の原典と新観測を優先する。

- Original DATA CP3806はpayload固定header14：token+0 i32bits、row count+4 i32、columns+8 i16、indicator stride+10 i16、row stride+12 i16。Extended DATA CP380eはheader20、同じ+0..10、+12..16 opaque/reserved word、row stride+16 i32。Nativeはnegative count/dimensionをusize化前に拒否し、checked演算で全spanを検査する
- 全rows×columns×indicator strideの表がheader直後にあり、その表全体の後に全row DATAが続く。行ごとにindicator/dataを交互配置しない。indicator stride0のgetterは0、非0のgetterは各entry先頭signed16を読む。pure2freshでstride2と4のfirst signed16値とpadding保持、2rows/2columns/row stride8の全data位置を照合した。nativeは実row有りのentry幅1を隣領域から読まずInvalidLength、>=2はpaddingを保持してfirst2byteを読む
- Sourceのcomputed getLengthはheader＋rows×（columns×indicator stride＋row stride）で、actual CP末尾のunknown tailを含めない。rawは全元配列を保持する。nativeもcomputed end<=payloadを検査しtailを保存、count0の正しいheaderとempty CP/不在を分ける。tokenとExtended reserved wordの任意bitsも正規化しない
- JDServerRowはfield幅の累積offsetを使い、各rowの開始はDATA側のstrideで進める。setServerDataはformat token一致やrecord stride一致を要求していない。nativeは実rowが有る場合に列数一致と各field spanがDATA strideへ収まることを要求し、row paddingを残す。count0のfull headerはspanが無いため列数0/stride0も保持し、過去metadataの幅に合わせて0値を補完しない。未実証のtoken等値/形式family等値を追加しない（F19のSuper metadata＋Extended DATAも有効）。NULL/mapping/unsupported/LOCでも全spanを先に検査する
- old/VLFの判定はenvelopeが所有する。RLE展開後も元compression flagは残るため、row consumerがそれだけでold圧縮と再判定しない。variable CP3901/arrayはfixed rowへ入れない。EOF/host RC/SQLCAは独立で、行の存在を正常statusやMoreへ変換しない

verification/source-row-boundaries.jsonは新規JVM2回、origin7、両形式×indicator stride0/2/4、signed negative4項目、opaque token/reserved、computed lengthの外のtailを照合した。全host発行indicator strideや非0一般indicator意味、output marker固定rowの実機列対応、native会話/LOC能力/GUIの成功を測ったものではない。F19/F27/F44の別実機/pure証拠と分ける。


### F55: 実機の2row×2column・NULLとExtended DATAを別経路で確認する

verification/source-rows-live.jsonはrootのSource新規接続2fresh。所有RPB作成ack→read-only derived-tableの2row/2integer query prepare→open→blocking factor2でfetch→追加SQLCA取得→cursor close ack→同RPB削除ack→local closeを同会話で行った。原典gettersで2rows/2columns/Extended DATA、indicator stride2、row stride8、NULLの−1と他の0、非NULL3値と行間8byteを確認した。値・SQL本文・raw・実識別子/digestを追跡へ保存していない。

両runのfetchはclass0/RC0だった。F19のhigh-level 1row終端class2/701とは条件が異なり、この2row fetchをEOFとみなさない。今回の初回2row後に追加fetchでEOFを調べたものでもない。追加SQLCAと行データを個別取得できた事実であり、全警告/同一返信SQLCAの内容やnative decoderの成功を補完しない。

socket login/read10秒・process90秒、異常時に自動反復や別cleanup会話を作らない。両runはcursor close/RPB deleteのreply成功、local close、stderr空/exit0。Cargo/GUI測定無しで性能値ではない。Source/実機の固定配置の証拠で、native SQL会話・marker output・LOC寿命・remote job終了ack・GUIの成功とは分ける。


F54補足: rootがJDServerRowCache.fetchの空block consumerを追加で直読した。SourceはDATA不在をcached0/end、DATA有りはそのgetRowCountをcachedへ取り、0rowではcolumn/strideのfield参照を行わない。独立Original/Extendedのcount0/column0/stride0 full headerも新規JVM2freshで受理を確認した（source-row-boundaries.json最終版）。nativeは空headerを空CPへ潰さず、count>0だけにmetadataとの列数/span整合を要求する。signed negative、declared column count/row strideのpolicy cap、header/CP完全境界は空でも検査する。これはpure consumer/getterの確認で、実機が常に0/0の空headerを発行するという観測ではない。

F54 count0補足の最終pure2freshは、indicator stride1も0rowならentryを読まないことを含む。nativeのstep1拒否は実row有りに限定し、count0では非negativeの宣言値を保持する。negative headerと現在policy上限は引き続き検査する。


### F56: 新規parameter descriptorと固定input rowの送信形式を確認する

rootはactual AS400JDBCPreparedStatementImplのconstructor/clearParameters/changeDescriptor/commonExecuteBefore/commonExecuteAfter/setNull/setValue/setValueExtendedIndicator、JDServerRow.isInput/isOutput、DBSQLDescriptorDSとDBSQLRequestDSの該当setterを直読した。Sourceは受信Superをechoせず新たなOriginal8+54N又はExtended16+64Nを作り、token1、現在parameter physical幅の合計、description word54/64、SQLData nativeType|1、各SQLDataのprecision/scale、元fieldCCSIDを設定する。name長/nameCCSIDと30byte名は0、parameter-type byteはsetterを呼ばず新規領域の0のまま。方向判定は元server metadataのF0 input/F1 output/F2両方を使い続ける。

固定parameter DATAは1row、token1、indicator stride2、全indicatorの後にphysical field slotが並ぶ。NULL−1/default−5/unassigned−7は全slotを0にし、通常値はindicator0で変換する。必要inputが未設定なら送信前に07001、F1へsetNullを含むsetValueを呼ぶとisInput判定でHY105となる。したがって出力専用予約をNULL送信に読み替えない。F1はpristine scalarの初期値をindicator0で送る（F57）。output期待時はORS04000000を加え、row CPはOriginal3811/Extended381f、block CP3814はu16の0。descriptor CPはOriginal3801/Extended381eで同番号のreply診断CPと文脈が異なる。

verification/source-binding-packets.jsonは新規JVM2回、両family各5fieldの新規descriptor/parameter rowをactual setter/writeから取得し、全payloadを独立big-endian literal配列と完全比較した。token/type/width/precision/zero names/zero方向/予約領域、indicator0/−1/−5/−7/0、通常整数と予約slot0、CPとmarker blockと指定bitmapの保持を確認した。high-levelの全分岐を実行したものではなく、その選択条件は上のSource直読と分ける。network/real host output marker/native SQLの合格へ広げない。

### F57: outboundの型・precisionと出力予約の初期bytesはraw metadataの単純echoではない

rootはSQLDataFactory.newDataのnative switchと各scalar classのgetNativeType/getPrecision/getScale、date/timestamp constructorとraw出力、SQLCharのpristine変換を追加で読んだ。verification/source-binding-defaults.jsonの新規JVM2回・各27caseは、接続していないSource connectionとISO conversion settingsでscalarを生成し、getterと初期出力を独立literal oracleへ照合した。通常testへJava依存は追加しない。

- fresh precisionはSMALLINT5/INTEGER10/BIGINT19、REAL24/DOUBLE53、BOOLEAN1、DECIMAL/ZONEDは検証済みp。SMALLINT/INTEGERのscaleは元scale、BIGINT/float/boolは0。nativeのopaqueな結果scale保持を理由に、非0 BIGINT scaleを黙って0へ変える入力実装にしない（bindingではUnsupported）
- fixed CHAR/BINARYのprecisionはwidth、VARCHAR/LONG/VARBINARYはwidth−2、GRAPHICはwidth/2、VARGRAPHIC/LONGVARGRAPHICは(width−2)/2、BLOB/CLOBはwidth−4、DBCLOBは(width−4)/2。DATE10/TIME8/TSはwidth、TS scaleはwidth19なら0、他はwidth−20。wire precisionはSourceのshort setter同様の16bitで、非numericのlarge precision bitsを残しても本体のwide physical lengthを切り捨てない
- fieldCCSIDは元rawを保持する。alias0/1のeffective server converterをfieldCCSIDへ勝手に書き換えない。CCSID65535のCLOB408はSQLBlob/native404、LOC CLOB964はSQLBlobLocator/native960になる。CHAR/VARCHAR/LONGのbit-dataは元452/448/456を使う。T6のLOC kind switchが964を常にClobにした実装は原典に反するのでBlobへ訂正する（native/raw964の情報は残す）
- F1出力予約はindicator0。pristine bodyは基本0、BOOLはF0、packed zeroは最終nibbleF、zoned zeroは全F0。CHAR/GRAPHICもsetを通らない初期状態は0であり通常の入力empty textのspace paddingと混同しない。ISO DATEは0000-01-00、TIMEは00.00.00、TSは0000-01-00-00.00.00と指定fraction分0。これらは出力専用のwire予約stubで、year0を正常SqlValueとして許可する変更ではない。既存StrictCodecで明示codecへ事前encodeし、通常入力の暦/時刻検証を迂回する入口を公開しない
- Sourceの固定parameter resultはcommonExecuteAfterで元の全parameterRowへDATAを設定する。F0 input LOCとF1 scalar出力の混在を、全marker LOC拒否で塞ぐ根拠は無い。拒否するのはF1/F2又は未知方向のLOC。F0 echoのprivate handleは入力statement所有のwire情報で、新しいresult/出力tokenへ登録しない。実機CALLの混在列対応は未確認のまま03/06で確かめる

原典constructor/getterを追加探索した1件を数え、codingのunplanned_lookupsは合計6（T7終了時5＋今回1）。この27caseはpristine純粋fixtureとgetterで、すべてのraw dimension/codec/host発行形式を測ったという意味ではない。


### F58: 実機のprepared INTEGER/NULL/UTF8 markerとfresh descriptorを2freshで確認する

verification/source-binding-live.jsonはSource新規接続2fresh、compression/VLF/prefetch/extended dynamicをOFFにしたread-only VALUESのprepared queryで、INTEGER値、明示NULL、UTF8の日本語＋ASCIIを3markerへ設定した。Source高位setterからexecute/fetchの結果が1rowで完全一致し終端したことを検査し、認証/属性交換後だけ挟んだ同streamの有界RAM tapでfresh Extended descriptorとparameter rowを確認した。

両runでdescriptor1e00/CP381eが1つ、token1/3field/description64/type nullablebit、整数width4/precision10、UTF8 VARCHARのcanonical precisionと元CCSID、空name/方向byte0を照合した。parameter CP381fはtoken1/row1/columns3/indicator stride2、全field幅の合計とDATA stride一致、指標0/−1/0、INTEGER big-endian値、NULL全slot0、2byte prefixの値4（UTF8 payload 4byte）と文字bytesを検査した。Sourceが使用したphysical幅をnativeの固定最大や可変prefix単位へ勝手に変換しない。

raw/SQL本文/実識別子/digestは保存せず、tapはstreamへそのまま委譲し元streamを復元してcapture配列を消去した。後続の別constant query/local close/stderr空/exit0も両fresh成功。socket login/read10秒・process90秒、失敗で自動反復や別cleanup会話を始めない。Cargo/GUIとの並行実行無し、性能値ではない。高位closeを個別RPB/descriptorのremote ackとは主張しない。

これはSourceの入力markerとwireの証拠であり、native BindingPlan/client/出力markerCALL/LOC寿命/GUIの合格ではない。出力予約stubのF57 pureと混ぜず、通常native testへSource/Java/実機依存を作らない。


### F59: DEFAULT/UNASSIGNEDの実機条件と初回失敗を分離して残す

rootのSource probeは、DECLARE成功を確認した同job専有の一時表に限り、default付きintegerへのINSERT、通常UPDATE、UNASSIGNED、DEFAULTを確認した。新規宣言は置換を使わず、作成ackと元のconnection/server identityが保たれる場合だけ同会話のDROPを許す。認証/属性後の有界RAM tapで指標とslotを確認し、SQL本文/値/raw/実識別子/digestは保存しない。

最初の条件はUPDATE対象列がmarker列のみで、stage4で失敗した。verification/source-binding-indicators-initial.jsonをそのまま保持する。stage4以前のdefault INSERTと通常UPDATEの値assertは通ったが、失敗の詳細段階・例外種別・SQLSTATEは取得できていない。原因をUNASSIGNEDのサーバー仕様や通信エラーと断定しない。guardがuncertainのためDROPは送らず、local closeのみ成功した。初回資源のremote状態は未確認のままで、後の成功で解消した扱いにしない。

rootはこの失敗の状態分類が不十分なまま、marker以外にも同値代入を明示する別UPDATE条件で新規2freshを実行した。この進行はdesign「検証と後続workflow」の通信不明時に次freshへ進まない安全方針に照らして不十分だった。初回状態を推定で正常化せず、追加実機試行はここで止め、内部実装/合成検証を進める。初回jobへの別接続cleanupは行っていない。

別条件のverification/source-binding-indicators-live.jsonでは、2freshともdefault INSERT/UPDATEが既定値、通常UPDATE後のUNASSIGNEDがその値の維持であることをassertした。各runのCP381fはdefault−5が2row、unassigned−7が1row、通常0が1row、負指標の全4byte slotが0。各runの同一会話DROP reply成功とSQLSTATE42704/code−204による不存在を確認し、local close/stderr空/exit0。初回との差の原因は未確認で、任意のUPDATEでUNASSIGNEDが成功するという一般化はしない。

socket login/read10秒・process90秒、各wrapperは初回失敗で自動反復しない。tapは同streamへ委譲/復元/消去、Cargo/GUI計測との同時実行無し。これはSourceとhostの条件付き証拠で、native binding/SQL会話/transaction/出力marker/GUIの合格ではない。通常testへJava/実機依存は追加しない。


### F60: LOB要求・返信のprefixと単位を原典直読とpure2freshで固定する

rootはactual JDLobLocator.getLength/retrieveData/writeData/free、DBSQLRequestDSのLOB/size/offset/compression/current-length/column/truncation setters、DBBaseRequestDSのbyte-array overload、DBBaseReplyDS.parseのCP380f/3810、DBLobData.overlay/getLength/adjustForGraphicを直読した。SQLDBClobLocator constructorはgraphic=true。JDServerRow constructorはscalarへordinal+1を渡し、各SQL*Locator.convertFromRawBytesはそのcolumn indexをJDLobLocatorへ設定する。外部native ordinalは0-basedのまま、必要なwire CP3828だけcheckedで+1する。

verification/source-lob-wire.jsonはnetwork無しの新規JVM2回。各10要求（length/read/column付きread、byte/graphic/empty write×truncate有無、free）のSource setter/write全packetを独立literal frameと比較した。read/lengthは1816/ORS84000000、CP3818 handle i32bits・3819 requested size i32・381a offset i32・381b F0・3821 F1、必要時3828 column i32。length-onlyはsize/offset0。writeは1817/ORS84000000、CP3822 true truncate=F0/false=F1、3818/3819/381a/381b F0/381d。freeは1819/ORS80000000、3818のみ。

重要: write CP381dは**FFFFの2byte＋i32 byte長＋body**。requested sizeはgraphicならbody byte長/2、CP内のlengthは常にbody byte長。empty truncateでも6byte prefixを持つ。F4のarray sliceではwhole array長をouter allocationに使うため余白が出るが、nativeは明示されたchunkだけのcompact prefix+bodyを所有し、caller backingの余りを送らない。Sourceのfull-array exact caseがそのcompact形を裏づける。Source clampをnativeへ移さず、offset/requested countはsigned32へcheckedで収まる場合だけ送る。文字数/UTF16 unit/byteを混同しない。

最初のpure literal比較は2byte FFFFを欠いた期待配列でwrite caseが失敗した。verification/source-lob-wire-initial.jsonに非合格として保持し、DBBaseRequestDS overload直読で期待値を訂正した後に全10case×2freshを通した。network/実機の再試行ではない。prefix不足の追加探索1件を数え、unplanned_lookups合計7（T8完了時6＋今回1）とする。

reply CP380fはempty CPと通常payloadを分ける。通常はpayload+0の2byteはSourceが読まないopaque、+2にsigned i32 declared length、+6からbody。Source pureでは非0 opaque prefixと余分tailを保持し、graphic consumerのadjustForGraphicはdeclared lengthを2倍してbyte lengthにする。nativeはchecked換算/ChunkBytes/全spanを先検査し、短形や負長を正常値へ補完しない。RLEはenvelopeのlogical bytesを使い、old/VLFはenvelopeのUnsupportedのまま、LOBだけを再展開しない。

reply CP3810のpayload先頭u16はsize selector。0はlength0、4はsigned i32、8はsigned i64。pureでは4/8の−1をSourceがそのまま返すことと、未知selector2でもSourceがi64として読んでしまうことを確認した。nativeは既知lengthの負値を拒否し、未知selectorのrawをUnsupportedとして保持して8を推測しない。known prefix外のtail/empty data/absence/重複と他CP順序はenvelopeに保つ。新規public LOC能力やhost ackの意味は作らない。

Source getter/pure packetの確認であり、DBCLOBの実機単位/全host短形やnative会話、remote free/transaction/GUIの成功ではない。F17/F25/F30/F31/F33の過去条件付き実機証拠と分離する。F59初回remote unknownをこのnetwork無しの結果で解消しない。

### F61: native openの属性・RDB・codec起点を原典とpure 2freshで確認

rootがactual DBSQLAttributesDS::setRDBName/setClientSupportInformation、DBBaseRequestDSの固定長converter overload、AS400JDBCConnectionImpl::setProperties/setServerAttributes、DBReplyServerAttributes、DBBaseReplyDS::parseを直読した。頒布jar版はこれまでと同じACS同梱JTOpen21.0.6（spec7.6.0.3）。vendor表現/helperソースはscratchのみ。新しい実ホスト接続は行っていない。

- RDBのsetterはCP3826（14374）、payloadはu16 CCSID＋指定固定長のencoded bytes。Source高位は明示RDB文字列だけをuppercase/18文字へpad・truncateし、CCSID37 converterで送る。nativeは明示callerのbounded canonical入力だけを受け、黙ったtruncation/defaultRDB/LIBL推測は行わない。pure独立literalはgeneric TESTDB＋space、CCSID37 prefix2＋name18＝payload20、CP inclusive26を確認した。これは環境のRDB名ではない
- support CP3825（14373）はu32。Sourceの分岐/記載はtrueauto40000000、>=5.4のlong column names20000000、>=7.1のlong schema names10000000とmultiple SQLCA02000000、>7.4のBoolean04000000。nativeが実装済みのmetadata/ordered SQLCA/Booleanだけを宣言し、未対応ROWID80000000を含むJava製品全maskはコピーしない。modern native subset76000000と限定subset46000000のsetter width/順序を別literalで照合した
- SourceのnewAutoCommitSupportはAS400 VRMが5.2.0以下で0、それより上はtrue-autocommit propertyがtrueなら2/falseなら1。nativeは明示mode2が必須で、mode1へfallbackしない。ExtendedF1のSource gateは>=4.4、SuperF2は>=5.4、decimal precision setterのgateは>=5.3。宣言/版gateは実ホストでのnative mode2成功の証明ではない
- SET成功後、Sourceは返信のserver attributesからserverCCSIDを読みconverterを作る。それ以前の同Impl converter_の代入は確認経路には無かった。nativeはSET/最終retrieve成功で各1件のvalid3804を要求し、requested clientCCSIDをserverCCSIDにしない。拒否応答に3804が無くcodec未確認なら、bounded opaque返信を保持してSQLSTATE復号/既定37補完をしない
- Source setServerAttributesはclass7/RC301,303,304をwarningとしてpostして続行し、class7/-704はclose/error、他nonzero classはerror。native mandatory negotiationでwarning後に必須設定を確認できない場合はUnsupported/negotiation未確認としてClosedにし、普通のSQL拒否と誤記しない。SQLCA/host class/RC/typed診断とrawを分離する
- Server attrsのparser optionはdate[0]/time[2]/commitment[7]、ISOは5/2、commitment mappingはF47の0/2/1/3/4。serverCCSIDはclient指定と独立、attrsはautocommit/decimal/extendedのechoを持たない。存在しないecho bitの検査を追加しない
- actual DBBaseReplyDSはSQL flag bit0のVLFとcompression wordの80000000(RLE)を解釈し、+30はgetter位置のみ。残りのopaque flagを勝手にnonterminalへ読み替える根拠はこの確認では得られない。nativeも未知bitをrawへ保持し、既知未対応stream/variable/VLF等と一般のunknown bitを混同しない

pure helperを独立literal条件付きで2 fresh JVM実行し、RDB＋subset46000000の76byte frame、subset76000000の50byte frame、CP/幅/順序が一致した。receiptは03-statement-client/verification/t4-source-attributes-pure.json。helper初回出力にmodern mask fieldが無かったため自己checkに加えて明示fieldを追加して最終2freshを取り直し、最終receiptだけをその根拠にした。raw packet/vendorコード/実識別子は追跡しない。Source F59の初回remote Unknownを、このpure検証や後続成功で解消したことにしない。

### F62: prepare実行側の名前・metadata・descriptor時点を原典とpure2freshで再確認

rootがactual ACS同梱jarのCFR成果物AS400JDBCStatement constructor/syncRPB/commonPrepare、AS400JDBCPreparedStatementImpl commonPrepareBefore/After/commonExecuteBefore/changeDescriptor、DBSQLRPBDS/DBSQLRequestDS/DBSQLDescriptorDS、DBBaseReplyDS parse、JDServerRow initialize、JDError getReasonを直読した。Sources jarの同名ファイルを開いた後、actual bundledのdecompiled位置へ戻して確定した。外部ソース照合は委譲していない。

- 通常statement名はSTMT＋IDの4桁、forward cursorはCRSR＋4桁。syncRPBはserver converterでprepare name CP3806とcursor name CP380bを付ける。based-on既定RPBを要求する分岐ではない。Source高位はcreate1d00をORS0でsendするが、nativeはF37/F53の明示ack/create成功の2freshに基づきORS80000000を使い、no-replyへfallbackしない
- normal prepareは1803、基本ORS8a000000にprepared marker要求00800000を加えて8a800000。SQL text→native kind→prepare option0の順。package無しを使用し、SQL分類/字句変換は持ち込まない。Source short/extended textの選択は>=5.4でextended、native callerの明示modeを黙って変更しない
- changeDescriptor1e00はcommonExecuteBeforeからparameter count>0かつ未作成等の条件で呼び、実parameterのlength/type/precision/scale/CCSIDに基づいてfresh Original/Extendedを作る。prepare直後にreceived marker/Super bytesをechoしたりNull/Defaultを補って作る処理ではない。T5で必要な変更は無く、T6の実Bindings/BindingPlan後へ結線する。prepare成功だけでdescriptorをremote Liveとしない
- DBBaseReplyDSのformat CPはcolumns3805/380c/3812、markers3808/380d/3813。空CPはformatを作らず、JDServerRowはnull formatをcount0として扱う。nativeはabsence/NoData/valid count0を保持して区別し、absenceを0へ補完しない。supplemental3811も保持し、package380bは未対応である。SQLCAは順序付きvectorへ追加され、後方diagnosticを捨てない
- Source normal prepareの非zero error classはnegative RCでthrow、他はwarningをpostする。JDErrorの追加1f00は理由/状態を求める経路で、SQL再実行ではない。~~native T5の受理をclass0/RC0だけに限定する初期案~~は03 D21で破棄した。Sourceの明確なpositive warning継続を捨てず、class0/RC0に加えてclass7/RC>0・valid Full SQLCAあり・全SQLCode>=0・全metadata/CP検証完了もknown warningとして保持し受理する。未知class/短未対応/negativeの全般Ready化や追加照会による回復は行わない。Sourceの全warning挙動を確認済みとする意味ではない

root独立literalのsetter helperを2 fresh JVMで実行し、named RPB2CPのframe76byte、prepare各kind1/2/3×Short/Extendedの6case、ORS2323644416（8a800000）、Short73/Extended75byte、CP/順序/prefix/CCSID37/field値を確認した。receiptは03-statement-client/verification/t5-source-prepare-pure.json。vendor表現/helper/rawはscratchのみ。ネットワークを使用しておらず、native SQL/追加describe/descriptor変更ackの実機成功へ拡張しない。F59のremote Unknownは継続する。

### F63: markerのNoDataとvalid count0をactual parser/getterのpure2freshで区別確認

rootがF62のDBBaseReplyDS/JDServerRowの分岐を直読し、完全な独立synthetic2800返信をactual bundled parserへ渡した。Original/Extended/Superのmarker CPそれぞれについて、空payloadはgetter null、valid zero-field headerはnonnull format/count0だった。CP不在もgetter nullで、JDServerRowはnull/zero-field formatのどちらもfield count0を返した。2 fresh JVMともliteral条件が一致、exit0/stderr空。receiptは03-statement-client/verification/t5-source-nodata-pure.json。

これはSource parserが不在/NoDataを同じnullへ縮める事実と、valid count0が別ownerになる事実の確認。nativeは元CP/metadata ownerを保持して三者を区別し、不在を確認済み0へ補完しない。Source内のnull count0処理を、実機がprepareへ必ず空CPを返すという主張に使わない。新しいsocket/実機/SQLは使用せず、F59 remote Unknownも継続する。vendor/helper/rawはscratchのみ。

### F64: prepareのtext版gateは認証後に確定したserver attributesのVRMを使う

rootがactual AS400JDBCConnectionImpl.getVRMとsetServerAttributesの代入前後、normal commonPrepareのextended text条件を再直読した。setServerAttributesは最初にas400_.getVRMでvrm_を初期化するが、返信を得た後にserverAttributes.getVRMへ置き換え、getVRMはそのvrm_を返す。normal commonPrepareの>=5.4 extended text判定はこの値を読む。認証時VRMとserver attributesのVRMが必ず一致するという根拠にはしない。

native T5の初稿はauthenticated_versionだけでextended textをgateしていたが、final attributesのVRMへ修正する。auth7.5/final5.3なら拒否、auth5.3/final5.4なら受理というowned loopbackを追加する。これは異なるVRMの組合せが実機で返ると観測した意味ではなく、原典の代入/利用のデータフローに合わせるものである。新しい実ホスト接続は無い。

### F65: 実行とCALL出力の高位分岐をactual bundled実装で再確認

rootがactual ACS同梱jarのAS400JDBCStatement.commonExecute、AS400JDBCPreparedStatementImpl.commonExecuteBefore/After/changeDescriptor、JDCursor.getOpenAttributes/openDescribe/processCursorAttributes、JDServerRow.getLength、AS400JDBCCallableStatement.commonExecuteBefore/getValue/registerOutParameterを直読した。存在しないCallableStatementImpl名ではなくactual CallableStatement classをjar一覧から取り出してCFRした。vendor表現/helperはscratchに限定し、新しいsocket/実ホスト接続は無い。

- normal実行はresultRow非nullなら1804、そうでなければ1805。180eはprefetch付きの別経路。基本ORS82000000、>=6.1のcursor attrs要求8000、CALLのsupplemental metadata20000はproperty条件付き。forward-onlyのscroll flag0、cursorのclose-at-commitはCP3830 D5で、transaction hold CP380fとは違う。JDCursorのread-only/select又はprocedure open属性は80、他の既定はf0。SQL分類/Java propertyやprefetchをnativeへ移植する根拠ではない
- first SQLCAはordered vectorの先頭。ERRD3は非queryの更新件数、queryの見積であり、CALLのresult countは別のERRD2。SourceはSQLSTATE01004をwarningへ振り分ける。負RCでもERRD6=1なら得たresultとsaved exceptionを保持する分岐がある。ERRP QSQFETCHの特別な継続とRC100/701/700のEOF分岐はこのmethodでは180e条件付きであり、1804/1805へ無条件適用しない。nativeは取得済み診断/部分結果を失わず、未知意味をReadyへ一般化しない
- CALLでfirst SQLCA ERRD2>0かつcurrent resultなしなら、同RPBでcursor.openDescribe（1804）しformat/first cursorを取得する。CALLを常にNoResultへ固定したり、ERRD3をresult countへ使う根拠は無い。SQLCA欠落/負countのnative境界は別途明示検査し、0へ補完しない
- descriptor1e00はparameterCount>0かつhandle未設定等の条件でfresh Original/Extendedを作り、Source高位はORS0のsend。native明示ackは安全設計として維持するが、実ホストが1e00/ORS80000000へ返すackは未確認である。prepare成功をdescriptor Liveへ読み替えず、必要なdescriptor更新送信前にはUnknownへ進める
- outputExpectedの実行DATAはcommonExecuteAfterで元の全parameterRowへ設定しrowIndex0を使う。出力取得は元のdirection/ordinalとfield widthを使い、NULLとmapping errorを別々に照会する。新しいreply metadataを無条件に元layoutと取り替えたり、F0 echoを新しい出力能力へ登録しない。ERRD1のJDBC return-value-parameter機能を未要求のnative出力slotとして合成しない

これは原典の分岐/配置/取得順の事実で、nativeコード/通常試験/実機CALLや混在output LOCの合格ではない。F59のremote Unknownは継続する。T6入力/出力の公開所有と各失敗境界は子の実装決定で固定する。

setter/literalの別経路は新規JVM2回・各Query/Change/Callの3case。>=6.1 subsetのORS82008000、Queryのみopen3809=80、全kindのscroll380d=0000/hold3830=D5/kind3812を独立CP配列へ照合し、Query70byte/他63byte。exit0/stderr空。high-level全branch/host受理の確認ではない。通常検証へJavaを持ち込まない。

T6結線時の設計条件: CALLのERRD2>0後に必要となるfirst-result open1804も、最初のsocket lease以前に同opで全encodeする候補とする。replyを見てSQLを再送したり、新operation scopeを開かない。query current-resultの存在とadvertised result数を混同せず、SQLCA不在/shortの未知値をkindだけでSome(1)/Some(0)へ補完しない。

F19の実機Query openはformat要求なしのORS82008000で、返信はSQLCAとCP3814の10byte payloadだった。prepare済みcolumn formatを使う経路なので、open返信にformatを必須としない。actual DBBaseReplyDS.parseは空の3814を区別し、非空の先頭8byteからholdable/scrollable/updatable/sensitive/isolationのビットを読む。実機の10byteを拒否せず、余りは保持する。JDCursor.openDescribeによるCALLの初回結果取得は別種の1804で、基本ORS8a000000・open属性80・scroll0。kind/hold CPを加えない。この分岐を独立literalに追加した最終版のpure確認は、新規JVM2回とも55byteの要求で一致した。通常Query openとは用途が異なり、CALLのホスト受理は未確認。

完全形のSQLCAと空のSQLCAを両順序で並べた独立の合成返信を、actual bundled parserへ新規JVM2回で渡した。両順序ともレコード2件を保持し、getSQLCAは先頭を選択した。空が先なら後続の完全形へ読み替えず、Source getterは0を合成した。nativeでは空に含まれない件数を確認済みの0とは扱わず、後続の値を先頭の値としても使わない。receiptのsqlca_order_runsを参照。

### F66: 行取得と2件目以降の結果取得の要求

rootがactual ACS同梱jarのJDServerRowCache.fetch、AS400JDBCStatement.getMoreResults/closeResultSet、JDCursor.close、DBSQLRequestDSのsetterを直読した。実機の既存証拠はF19とF37。新たなホスト操作は行っていない。

- 通常の前方行取得は180b。~~Source cacheのORSは86000000~~。Source constructorは84000000、native要求は86000000（後段の訂正を参照）。CP380eはNextのu16=0、CP380cは正のi32 blocking factor。可変欄圧縮は別分岐。class1/100・class2/701は最終ブロック、class2/700は最終ブロックとカーソル閉鎖。DATAが同梱されれば最終行も読む。成功応答に有効なDATAが無い場合もSourceは終了として扱い、次の取得を要求しない。
- 2件目以降は先行結果をF2でcloseしたあと、残数が正のときだけ同RPBで1804を送る。基本ORS8a000000、VRM6.1以降は8000を追加する。CP3809のopen属性は80。5.3以降は前方カーソルのCP380dを付ける。kind/hold/markerは送らない。CALLの列定義が無ければSourceもエラー。通常の初回CALL openとのORS差はF65も参照。
- 前のカーソルが既に閉鎖済みと分かる場合、Sourceの通常closeResultSetは追加closeを送らない。nativeの既知閉鎖と明示close応答の契約は分けて記録し、未知状態を再利用可能にしない。
- Source setterと独立した送信全バイト列を新規JVM2回で照合した。行取得は58byte、次結果は両ORSとも55byteで一致。合成試験のreceiptは03-statement-client/verification/t7-source-fetch-pure.json。

実機での複数結果、native実行結果、Windows GUI、F59の未確認事項は本調査の対象外。

DATAの有無は追加の合成返信で確認した。通常のOriginal/Extended DATAについて、CP不在・空payloadはSource getterがnull、実ヘッダー付き件数0は非nullで0を返した。JDServerRowCache.fetchはnullのみをステータス以外の終端条件にする。nativeではclass0/RC0の有効な件数0をMoreとして返し、呼び出し側が次の操作を選ぶ。EOFステータスは行数と独立に維持する。

F66の「通常の前方行取得は180b、ORS86000000」はnative要求の値として正しいが、Source cache constructorの値という読み方は誤り。rootがJDServerRowCache.fetchの符号付き定数を再確認したところ84000000で、F48の記録と一致する。F19の実機送信では86000000が記録され、F37の独立要求と本合成試験も明示的に86000000を指定した。観測経路間のビット差の原因は未確認。nativeのSQLCA要求を維持し、Source constructorの値へ読み替えない。

### F67: カーソル・descriptor・RPB・保存済み結果を別々に解放する

actual JDCursor.close、AS400JDBCPreparedStatementImpl.close、AS400JDBCStatement.close/closeResultSet、DBSQLResultSetDSをrootが直読した。通常のカーソルcloseでは180a CP3810を使い、全体終了のF0と、後続CALL結果を維持するF2を分ける。既に閉鎖済みのカーソルに新たなcloseを要求しない。明示応答の既存実機証拠はF37のF0とRPB delete。F2の明示応答は未確認。

Sourceのprepared statementはdescriptorが作られていれば1e01を送ってから親closeへ入る。親closeはカーソルを処理し、1d02のreplyを読み、1f01を送ったあとでIDを解放する。F19では先にアプリ側がカーソルをcloseしており、実機で180a→1e01→1d02→1f01の順を観測した。nativeは子から閉じる方針を維持し、降順の依存関係を外さない。Sourceの未取得結果を開く分岐や返信を待たない送信をnativeのcleanup成功と同一視しない。

actual constructor/setterにreply要求80000000を指定した独立literal試験を2 JVMで実行した。180a F0/F2の47byte、1e01/1d02/1f01の各40byte、RPB番号とdescriptor番号を区別する配置が一致した。Source高位の1e01と1f01はORS0であり、明示ack要求の配置確認は実ホストがackを返す証拠ではない。receiptは03-statement-client/verification/t8-source-cleanup-pure.json。既存のF59以後、新しい実ホストの操作は行っていない。
