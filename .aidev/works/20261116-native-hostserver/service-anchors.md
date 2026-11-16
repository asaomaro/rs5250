# ホストサービス原典・機能索引

rootによる2026-11-16時点の調査。配布binary/sourceの版/hashはprimary-sources.json。`access/`は`com/ibm/as400/access`、`data/`は`com/ibm/as400/data`。展開物はscratchのみ。表は機能の所在であり、未観測のwire・実機成功を断定しない。実装前に該当原典を開く工程を各独立workへ持たせる。

| 機能 | 原典アンカー / root確認した境界 | 移行元の機能索引（公開APIを維持する根拠にはしない） |
|---|---|---|
| 共通header/相関 | access/ClientAccessDataStream get/set群、AS400ThreadedServer ReplyList/remove/newCorrelationId/receive。20byte header、同相関の複数返答の順序 | transport/内の共通I/Oは機能索引のみ |
| 属性/認証/service開始 | SignonExchangeAttributeReq/Rep、SignonInfoReq/Rep、AS400XChgRandSeedDS、AS400StrSvrDS/ReplyDS、AS400ImplRemote.getPassword、SignonConverter、AS400 public setter/resolveUserId | signon/port-mapper/auth helper群 |
| 終了 | AS400EndJobDS（SQL/command/signon等でreq/templateが異なる） | 各connection close |
| SQL本体 | DBBaseRequestDS.initialize/dataStreamReady/lock、DBSQLRequestDS FUNCTIONID群、DBBaseReplyDS.readAfterHeader、DBSQLDADataFormat/DBDataFormat | db/db-connection.ts、query/execute/statement関連 |
| SQL値 | SQLDecimal + AS400PackedDecimal、SQLNumeric、SQLGraphic、SQLVarchar、SQLBlob/Clob/locator群。各型・CCSID/Null/precision/scaleを別に保持 | dbのresult/marker/decimal/LOB関連 |
| 取り込み/plan | SQL処理の上位consumer。現物索引は下記。ACS側のplan解析classと実測は個別work researchで特定するまで未確認 | db/plan-cache.ts listPlanCache→DUMP_PLAN_CACHE_TOPN、plan-capture.ts、plan-model.ts、plan-column-text.ts、upload/insert系 |
| command/program | RemoteCommandImplRemote.runCommand/runProgram、RCCallProgramRequestDataStream、RCCallProgramReplyDataStream、RCCallProgramFailureReplyDataStream | command/command-connection.ts、command-datastream等 |
| service-program | RemoteCommandImplRemote.runServiceProgram→QZRUCLSP、ServiceProgramCall.run。先頭7引数、return領域・alignment・DSL差 | command/service-program.ts |
| PCML | data/ProgramCallDocument、PcmlDocument.callProgram、PcmlProgram.callProgram、PcmlData、PcmlSAXParser。program/service-programのschemaであり独立host serviceではない | command/pcml-{read,parse,layout}.ts、program-args |
| QGY object/user/job | access/ObjectList/JobList/UserList、ListUtilities.closeList/retrieveListEntries、QGYOLAUS/QGYGTLE/QGYCLST。handle寿命は接続と別 | list/openlist.ts、{object,user,job}-list.ts |
| spool一覧/属性/本文/応答/削除 | SpooledFileList、SpooledFile、NPSystem、NPConversation、NPDataStream、NPCPIDSplF、PrintObjectInputStreamImplRemote。read rc0/18/19の区別をbinary直読 | spool/spool-list.ts（QGYOLSPL経由）、netprint-{connection,datastream}.ts。QGY経由一覧とNP経由本文を混同しない |
| IFS | IFSFileImplRemote、IFSExchangeAttrReq/Rep、IFSOpenReq/Rep、IFSReadReq/Rep、IFSWriteReq/Rep、IFSListAttrsReq/Rep、IFSCloseReq/Rep、IFSRenameReq、IFSDeleteFileReq、IFSCreateDirReq、IFSDeleteDirReq | ifs/{ifs-connection,ifs-datastream}.ts |
| DTAQ | BaseDataQueueImplRemote、DQExchangeAttributesDataStream、DQReadDataStream/NormalReplyDataStream、DQWriteDataStream、DQCreateDataStream、DQDeleteDataStream、DQClearDataStream、DQRequestAttributesDataStream | dtaq/{dtaq-connection,dtaq-datastream}.ts |
| DDM | DDMDataStream、ClassDecoupler.connectDDMPhase1/2、DDMEXCSAT/ACCSEC/SECCHK request/reply群、AS400FileImplRemote。DRDA/DSSとsecurityは一般host frameから分離 | ddm/ddm-connection.ts（元実装はwrite主）、record-layout.ts/column-meta.ts/encode.ts/ddm-datastream.ts。read/lockを実装済みと誤認しない |

## 原典の確認深度

共通・認証・上記byte境界の根拠はresearch F4–F19。SQL/IFS/DTAQ/program/NP/DDMの代表classはACS同梱binaryをCFRで展開してrootが読み、公開同版sourceとの該当箇所を比較した。PCML/QGY等は同版公開sourceの経路を読み、全classのbinary同値を断定しない。全serviceの全methodを直読済みという索引ではない。具体的操作のbytes/意味値/失敗/取消・詳細constructor観測はそれぞれの独立workのresearchでrootが実施する。

## 現時点で未確認の実機条件

.env.verifyに所有付きlibrary/IFS一時領域/deviceの指定が無い。既存資産へ推測で書かない。接続のみ2反復の成功を業務操作へ配賦しない。SQL QTEMP等の接続専有資産は個別workで原典・実機から所有/寿命を確かめて使う。共有のlibrary/IFS/DTAQ/DDM/spool変更の専用資産が必要になり、他の独立作業でも進められない時点で必要事項をまとめて利用者判断へ出す。
