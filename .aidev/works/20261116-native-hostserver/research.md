# 調査: nativeホストサーバー群の全体境界

数値ownerの現所在地は `20261116-native-hostserver-auth-core/fixture-owners.md`（.aidev/works相対）。観測時の裸ファイル名は同表で解決し、通常試験dataを単一ownerとする。

## 調査の問い

- Q1: 機能領域をnativeの各提供責務へ漏れなく分けられるか。旧TS exportを公開互換契約へ誤用していないか
- Q2: ACSのどのbinary/classと取得可能な同版sourceが各機能の正典か。ライセンス/表現持込み禁止/再現性をどう守るか
- Q3: 共通20byte frame、port mapping、service開始/認証/close、相関/連続返答/例外の実手順は何か
- Q4: credentialの単位/正規化、password level0/1・2/3・4、DES/SHA/PBKDF2、seed/追加要素の実bytesと未対応境界は何か
- Q5: SQL型/精度/Unicode/DBCS/Null/marker/LOBとstatement/plan/取り込みのbyte契約と寿命は何か
- Q6: command/program/service-program/メッセージ/PCML/QGYの呼出し/引数/戻り/handle/cleanupは何か
- Q7: spool/netprint・IFS・DTAQ・DDMのformat/副作用/部分失敗・取消・closedの契約は何か
- Q8: 既存Rust資産のowner/strictness/予算/秘密の前提と、未実装I/O/TLS/cryptoの境界は何か
- Q9: 実機で現在どの経路/機能を確認でき、専用の所有資産・追加判断が必要なものは何か
- Q10: service間共有と子work分割の依存/テスト境界/具体的アンカーはどうなるか

## 判明した事実

- F1: Rust workspaceはbase/ebcdic/scs/tn5250/server/desktopの6crateでhostserverは未存在。TN同位のためTNのreader/budget/Bytes/auth-eventをhostserver共通APIと扱わない。内部現物の詳細索引はinternal-anchors.md（root委譲、Rustのみ/実行なし）。低位codecは置換/FFFDを返す場合がありstrict拒否ではない。base汎用error/identifier/SQL要約は秘密を自動redactしない
- F2: ローカルACS配布acsbundle.jarのlib/jt400.jarをscratchへ抽出。manifestのcom.ibm.as400.access系はJTOpen21.0.6、spec7.6.0.3。SHA256等はprimary-sources.json。HOD用SignonServerは別acshod2.jar utilities配下。ACSの利用binaryを優先し、公開sourceの版数だけで挙動同一とはしない
- F3: この環境からIBM/JTOpen Git cloneとtag license URLは404。検索cacheだけで現行repo/source取得済みと扱わない。公開配布の同版sources.jarをMaven Centralの固定URLから取得し、license.html/各Java冒頭でIBM Public License1.0をrootが確認した。IBM公式の説明もIPLと明記（https://www.ibm.com/support/pages/what-difference-between-jtopen-and-toolbox-lpp）。逐語転用/同梱をせず、bytes/定数/手順という事実から独立に書く。参照sourcesはscratchのみ
- F4: rootがACS HOD utilities.SignonServerをdecompileして直読。connectはas-signon（SSL名as-signon-s）のport mapper449、固定fallback8476/9476、52byteの属性交換7003、version1/clientlevel10/8byte client seedを用い、CP1103/1119/112Eを読む。disconnectは20byte/7006。実際のgetSocketはnew Socketなので、このhelperのuseSSL名だけをTLS実装済みの根拠にしない。これは属性照会helperで、全サービスの資格認証ではない
- F5: ACS同梱jt400のSignonExchangeAttributeReq/AS400XChgRandSeedDS/SignonInfoReq/AS400ImplRemoteを公開同版sourceとbinary参照で読む途中。属性要求server E009は7003/clientlevel10、hostcnnは7103/clientlevel0。SignonReqのpassword token長8/20/その他64に種別1/3/7、CP1105、useridCP1104、clientCCSID1200、serverLevel>=5でCP1128。level>=18の追加factorCP112FはUTF8CCSID1208。nativeで対応する機能/未知levelの拒否はdesignで確定し、Source全機能の対応を先取りしない
- F6: SignonExchangeAttributeRepにはcommentと処理の不一致がある（level2/3をAESと呼ぶcommentがあるがAS400ImplRemoteの実分岐はSHA-1）。passwordLevel未指定はjt400では0、HOD helperは-1。trimUnicodeSpaceは末尾0000/0020/3000を除くが全空白で境界例外になり得る。当初未確定だったlevel4 PBEKeySpecの実エンコーディング/補助scalar/不正unitはF9の数値観測で更新した。動的返答offsetとnative admissionは別の確認対象

- F7: .env.verify確認後、rootが匿名実機でACS HOD SignonServerと独立した有界socket実装の2経路を2反復（各別接続）して照合。いずれもmapper5byte、7003要求52byte/返答94byte/template4/param5個、passwordLevel3/MFAfalseが一致。7006 close20byteを送り、認証/パスワード/副作用操作は一切送らない。host名/seed/job/通信/deriveddigestは保存せずsafe receiptだけlive-attributes-observations.json。native Rust clientの成功でもauth/TLSの合格でもない

- F8: ACS同梱jt400 SignonConverter.charArrayToByteArray(char[],boolean)を全65536unit×upper無/有×freshJVM2回で観測一致。受理98/107、拒否65438/65429、受理出力は1unit+space padding計10byte。国別特殊文字は汎用CCSID37と別に#/$/@へ対応する（例U00A3→7B、U00A5→5B）。旧TSの汎用codec37+String uppercaseをそのままnative認証へ持ち込まない。raw converterの観測でありAS400 public user admission/高位Unicode hash正規化の証明ではない。数値ownerはacs-credential-units.json/credential-unit-observations.json

- F9: 実同梱AS400 public setter/resolveUserId→AS400ImplRemote.getPasswordを9合成user×17合成password×5level=765行、freshJVM2回一致。正常408、AS400SecurityException240、setter長不正85、末尾trimの全空白/全NULによるSource配列例外32。level2/3正常208は独立Python SHA-1計算と一致、level4正常120はsalt/UTF8入力PBKDF2-HMAC-SHA512(10022/64byte)/substituteの独立計算と一致。UTF16BEをPBKDF2入力にする候補はNUL HMAC keyのpadding等価8例だけ一致し、残112例は不一致。saltと最終hashのuseridはUTF16BE。saltの最後4unitがsurrogate片割れになる例はJDK Charset置換FFFDを観測した
- F10: F9は上位auth成功の証明ではない。Source public username setterは入力UTF16長10を検査してuppercase、resolveは先頭digitへQを付ける。数字10unitは11unitとなり、SignonInfoReqのwire useridコピーは10byte、SHAのuseridも10byte相当へ切られる。AS400ImplRemote level0/1のraw計算には空passwordを受理する例がある。nativeのadmission/情報保持/失敗分類はdesignで明示し、Sourceの切捨てや配列例外をそのまま持ち込まない。level2/3は末尾0000/0020/3000 trim、level4はそのtrim無し。fake値以外を当fixtureへ入れない
- F11: 同梱request constructorの合成42行を2JVM一致で測定。属性要求4行、5serviceの7001 seed要求5行、password substitute8/20/64×serverLevel4/5/18×factor有無のsignon18行、各substitute×5serviceの7002開始15行。7001の時刻seed20..28は明示zero-normalize。level<18へ渡したfactorはSource frameへ載らない。全header/LL/CPは数値owner acs-common-messages.jsonに一元化（native成功件数ではない）。詳細条件/hashは各observations.json

- F12: 公開AS400.checkPasswordNullAndLengthはnullとUTF16長>128を拒否するが空配列を拒否しない（同版source AS400.java:5788、setPassword(char[]):4875）。これは計算helperのF10と区別する。全接続経路/hostが空passwordを受理する意味ではない
- F13: 共通headerのlength@0/u32、headerID@4/u16、server@6/u16、instance@8/u32、correlation@12/u32、templateLength@16/u16、reqReply@18/u16はClientAccessDataStreamのget/set群。AS400ThreadedServer.newCorrelationId:279は0を飛ばし、ReplyList.remove:91は同じ相関の複数返答の順序を維持、receive:290はdaemon失敗をpending replyより優先する。単一frame=操作完了ではない。AS400EndJobDSの実ACS binaryもroot直読し、SQLだけ40byte/template20/1FFF、command20byte/1004、signon20byte/7006を確認。IFS/DTAQ/print/DDMまで同じ終了要求と推測しない
- F14: SQLはDBBaseRequestDS.initializeで共通header後20byte templateを持ち、return/fill ORSは@28/@30、RPB@34、marker descriptor別欄@36、count@38（source:241および実ACS decompile同method）。DBSQLRequestDSの1800〜1819はprepare/describe/execute/fetch/commit/rollback/LOB/cancel/free等を個別要求にする。DBDataFormatはtype/length/scale/precision/CCSID/locatorを別に持つ。SQLDecimal.convertFromRawBytes:85はAS400PackedDecimal経由BigDecimalで保持する。従ってbinary float一種への収束は事実上の精度保持にならない。AS400JDBCConnectionImpl:4355はLOB field thresholdを15728640で頭打ちするがnative全体のメモリ上限の証明ではない
- F15: IFSReadReqの実ACS binary/sourceをrootが照合。DSL<16はtemplate22/relative32bit、>=16はtemplate38/relative64bitへ切替え旧offsetを0にする（req0003、handle@22、length@34）。IFSDataStreamReq.setData(long)はlittle endian、同classのStringはUTF16BEであり、名前に依存して一律endianを仮定しない。IFSReadRep.getDataはLL@24から6を引きdata@30を取り出す。nativeではLL/offset/lengthの検査が必要。open/write/list/rename/closeの詳細wire観測は未確認、source class索引はservice-anchors.mdへ記す
- F16: BaseDataQueueImplRemote.read:208はpeekとwaitを別にDQReadDataStreamへ渡し、reply8003はentry/sender/key、8002+F006はentry無しとする。実ACS DQReadDataStreamもroot直読し、template28、req0002、key有無@40、search@41、wait@43、peek@47、optionalkey CP5002@52を確認。通常readはキューから消費するため、読み取りという名称だけで無副作用に分類しない
- F17: 実ACS RCCallProgramRequestDataStreamとRemoteCommandImplRemote.runServiceProgramをroot直読。program要求1003/E008/template23、パラメータはLL+CP1103+maxLength+usageで、IN/OUT/INOUT/null、圧縮とDSL差がある。service programはQZRUCLSPを通常program呼出しへ包み、先頭7引数と利用側引数、void時も返却領域4byteを持つ。PCMLは別serviceではなくProgramCallDocument→PcmlDocument.callProgram→PcmlProgram.callProgramでProgramCall/ServiceProgramCallを構築する（同版公開source data/配下。access/ではない）。PCMLの文書型/配列/符号化/上限/外部entityはnativeで個別契約化が必要、未観測の全言語機能対応を先取りしない
- F18: QGY一覧の資源寿命はcommand connectionの寿命と同一でない。UserList.load:479はQGYOLAUSを呼び、返却listInformation@8から4byte handleを採る。ListUtilities.closeList:154はQGYCLST、取得はQGYGTLEを別に呼ぶ。同classのrefresh/wait/getListEntriesをroot直読。close失敗を正常終了に数えたり、最終化任せで確実に解放されたと主張しない
- F19: 実ACS PrintObjectInputStreamImplRemote.readはNPDataStreamのREAD/handleとNUMBYTES属性で要求し、rc0/18を実データ長、19をデータ無しEOFとして区別する。SCS decoderは取得側の代用ではない。DDMDataStreamは20byte hostserverとは別の6byte DSS、32767境界/continuation/chaining/same-correlatorを持つ（実ACS binary/source root直読）。ClassDecoupler.connectDDMPhase1/2のEXCSAT→ACCSEC→SECCHKは別security交渉で、signon7004/一般7002をDDMへ流用しない。native DDMの暗号/record/update成功は未確認

- F20: ACS同梱AS400.connectService/isConnected経路を新しいJVM/AS400 instanceで2反復し、signon/command/database/IFS/DTAQ/print/central/DDMの8serviceがいずれもconnected=true。GUI prompt無し・ supplied profile固定・10秒connect/read timeout・明示平文で、操作は接続/切断だけ。パスワード/host/user/job/通信は出力せずlive-service-observations.jsonへsafe booleanを記録。同一実装の反復であり独立wire認証照合・Rust・TLS・各業務操作の合格ではない。secret envはNode scratch loaderがprocess envとしてJavaへ渡すのみで未読、通常製品依存ではない

## 影響範囲

hostserver新crate、既存base/ebcdic/scsの狭いowner入口、後続nativeサーバー/CLI/MCP。既存TN/private資産の袋化や全再輸出を避ける。前workWindowsGUI保留は別のまま保持する。

## 実現性 / リスク

認証/可変長応答/Unicode/副作用の順序・取消・予算・秘密が跨がる。単独で検証・着地できるサービス群へ分け、各独立full workで具体的な要求/返答の原典・合成・実機研究を設計前に行う。全体調査はその責務と依存を決めるためのもの。Q3–Q7の全wire layout、全serviceのnative/実機試験は未完であり、実装可能性の全数認定には使わない。所属と調査ゲートを確定せずcodingへ流すことは禁止する。

## 実装アンカー

既存Rustはinternal-anchors.md、primary側の各serviceと移行元機能索引はservice-anchors.md。新crate/service/transport/crypto ownerは未実装（design/architectureで割当てる）。split-candidate.mdは独立contextの未承認案で、primaryの認定や実装APIにはしない。

## 実装時の注意

原典のclass/methodと事実だけ持ち帰り、コード/コメント/独占物をrepoへ入れない。資格情報/seed/token/実返答/実job情報を一般Debug/エラー/追跡へ含めない。Sourceの無制限確保/未検証fallbackや固定offsetを安全なnative契約とみなさない。

## designへの申し送り

- Q1/Q2/Q8: service-anchors.md/internal-anchors.md/primary-sources.jsonで機能・原典・既存ownerを固定した。新規native APIでありTS互換表は作らない
- Q3/Q4: F4–F13で一般host frame/認証要求/単位/実計算の初期事実を得た。共通pure coreとI/O接続を独立workにし、DES/境界/返答decode/失敗分類をそのresearchで完結してから実装する。現物数値ownerは再利用できるが手順の記憶を直読の代用にしない
- Q5/Q6/Q7: F14–F19とservice-anchors.mdに各サービス・共有の境界と詳細未確認の所在を記した。SQL、program/PCML、QGY、spool、IFS、DTAQ、DDMを独立full workへ分け、具体的layout/取消/副作用・値・上限は各workのresearch/designゲートで確定する。未確定なbytesをこの全体designで推測しない
- Q9: F7/F20により匿名属性と8service接続の利用可否を確認。実データ操作やTLS/Rustは未確認。所有付き専用資産が必要な変更操作は条件が揃うまで触らない
- Q10: 単独検証できる低結合の独立workが適切。共通pure→接続→service、SQL workflowはSQL後、QGYはprogram後、spoolはQGY/program/SCS後という依存を設計で確定する。DDMはI/O/秘密を共有できても一般host frame/bootstrapを流用しない
- crypto/TLS候補のprimary APIを開いた: des0.8.1（https://docs.rs/des/0.8.1/des/）、rustls0.23.46（https://docs.rs/rustls/0.23.46/rustls/）、zeroize1.9.1（https://docs.rs/zeroize/1.9.1/zeroize/）。DESは既存host認証用の低位block primitive、rustlsはsocketを所有しないTLS機構、zeroizeはcompilerによる消去除去を避ける機構。これらの存在をnative全secretの消去/OS実装済みという証拠へしない。依存組合せ/MSRV/feature/licenseは利用workで現物確認しCargo.lockへ固定する
- Windows入力desktopは再確認でもScreen-saver/アクセス拒否。旧workのGUIを合格へ変更しない。本workのpure/client試験はGUIに依存しない
