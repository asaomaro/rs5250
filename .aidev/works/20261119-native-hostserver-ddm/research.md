# 調査 — IBM i DDMレコード書き込み

## 調査の問い

- Q1。既存サインオンとDDM専用の属性・認証をどう接続し、どの応答で認証を確定できるか。
- Q2。DSSの長さ・連続セグメント・連鎖・相関と、書き込み用オープンの要求・応答はどの形か。
- Q3。行の幅・間隔・NULL表・複数行の書込と終了をACSはどう扱うか。何を成功として数えられるか。
- Q4。元製品の型、列情報、read・position・lockの実装範囲はどこまでか。Rustで共有できる所有者は何か。
- Q5。専用の実機対象でどこまで観測できたか。

## 判明した事実

### F1。DDM専用の認証

配布ACSの `acsbundle.jar` から同梱jt400のDDM・AS400・Recordの該当クラスをリポジトリ外へ抽出し、CFRで展開した。 `PortMapper` はDDMサービス5に既定平文446・TLS448を選ぶ。 `AS400ImplRemote::getConnection` は通常のサインオンでpassword level等を確定し、DDMソケットでは `ClassDecoupler::connectDDMPhase1/2` のEXCSAT→ACCSEC→SECCHKを行う。DDMには一般の20バイトサービスヘッダーや7001/7002を送らない。

`DDMEXCSATRequestDataStream` は `0x1041` 内のEXTNAM `0x115e`、SRVNAM `0x1147`、23組のu16マネージャーIDと水準 `0x1404` を送る。 `DDMEXCSATReplyDataStream` は `0x1443` とEXTNAMを扱う。実機で要求126・形式1、応答138・形式3、相関0。既定の識別名とマネージャー水準はローカルACS生成と実機の数値構造を照合できる。応答のジョブ表示は証跡の対象外。

`DDMACCSECRequestDataStream` の通常パスワード方式は `0x106d` 内にSECMEC `0x11a2`、SECTKN `0x11dc` と8バイトの種を送る。レベル0/1のDESは6、レベル2/3/4のSHAは8。 `0x14ac` の機構、種と認証状態を確認してから `DDMSECCHKRequestDataStream` の `0x106e` を送る。通常方式は同じSECMEC、ユーザー `0x11a0` 10バイト、置換値 `0x11a1`（8/20/64バイト）を使う。ACSは条件が成立した追加要素に `0xd142`（先頭u16の0、u32 CCSID1208、u16の長さと値）も持つ。実機は機構8、ACCSEC両方向28バイト、SECCHK54バイト・置換値幅20。 `DDMSECCHKReplyDataStream` の返りは `0x1219` と `0x11a4` の成功0が必要。実機は相関0・形式2・21バイトで `0x1149` severity 0と `0x11a4` status 0。暗号化ユーザー方式9、Kerberos、トークン、RDB指定の経路は同クラスに別にあり、元のNode版は通常のパスワード方式だけを呼ぶ。レベル4、追加要素、TLSの新規DDM実機は未確認。 [実機の投影](verification/acs-ddm-readonly.json)

### F2。DSSフレームと連鎖

`DDMDataStream::{getLength,write,construct}` のDSSは全長u16、`0xd0`、形式とフラグ、相関u16の6バイト。その内部の通常オブジェクトはLL/CP各u16でLLに4バイトのヘッダーを含む。形式の下位2ビットは要求1・応答2・オブジェクト3、chainedは0x40、同一相関は0x10、エラー継続は0x20。ACSは最初の32767バイトに後続があるとLL `0xffff`、続きには長さu16と本体だけを置き、途中は `0xffff`、末尾は2以上32767以下の長さを置く。合成70,000バイトで長さ `ffff,ffff,1176` を実ACSで確認した。S38BUFの32763バイト超の本文で内部LL `0x8008` と追加u32長が付くのは `DDMObjectDataStream::getObjectS38BUF`。物理DSSの後続セグメントと、相関を持つ別DSSの連鎖は独立する。

`AS400FileImplRemote::newCorrelationId` は操作用に1〜32767を使う。 `sendRequestAndReceiveReplies` は同じ要求の連鎖を終端まで受け取る。`AS400NoThreadServer::receive` は各DSSに記載された相関値を照合し、SAMEフラグを連鎖受信の条件にしない。 `DDMEXCSAT/ACCSEC/SECCHK` の新規実機はすべて相関0、オープンが同じソケットの相関1。受付前の長さ・許容型、受信完了の相関とチェーン終端を個別に検査できる。

### F3。S38OPENとS38CLOSE

`AS400FileImplBase::createUFCB` と `DDMRequestDataStream::getRequestS38OPEN` の転送は `0xd011`、DCLNAM `0x1136` の8バイト、S38UFCB `0xd11f`。非SSP、コミット制御なし、順次書込のみのUFCBは106バイトで、要求全長132。ファイル・ライブラリー・メンバーは各10バイト、システムCCSID、空白詰め。ライブラリー／メンバーの2バイト識別子は0x0048/0x0049。オープンオプションは位置46の `0x1012`。位置56の0x20はブロック、位置60の0x02はNULL対応。位置80からレベルチェック指示0、順次オプション `0x003a` と `0xc0`、ブロック数、レコード形式 `0x0009` と1/1、名前10、末尾0x7fff。これらは合成名を用いた実ACSの生成結果と一致した。

`DDMS38OpenFeedback` の `0xd404` はDSS先頭から、開設種別10、ファイル11・ライブラリー21・メンバー31、レコード長41、出力バッファ49、許容ブロック件数71、間隔73、ファイル形態75、可変長／NULLフラグ89、NULLフィールドマップの位置90、CCSID98。正常属性の構造と長さは原典のアクセス位置を根拠にしており、新規実機の肯定は未確認。 ACSはReply・Objectの両ストリームをサービス5に登録し、`AS400FileImplRemote::openFile/lookForCodePoint` は相関済み応答のCPで肯定を選ぶ。肯定の実機DSS種別は未確認。

新規の別4接続で私有一時ライブラリーの不在ファイルを読み取り専用で選んだ。ACS高位 `SequentialFile::open` と直接 `AS400FileImplRemote::openFile2` の各2回とも `0xd011` 全長135（UFCB109、読み取り用フラグ0x1022）に、同相関の `0xd201` 形式2・全長176・severity 8が返った。 `DDMAS400MessageReply` が `0xd112` の固定IDと `0xd116` のテキストを読み、CPF9812と、テキストが示す選んだファイルの不在を確認した。このテキストや識別子は記録しない。属性を得た正のオープンや書込用オープンの実機をこの観測で代用しない。

閉じる `DDMRequestDataStream::getRequestS38CLOSE` は `0xd004`、全長27、同じDCLNAM、 `0xd121` 値2。 `AS400FileImplRemote::close/verifyS38MSGRM` は単一の `0xd201` とseverity 0を検査する。実機の正のS38CLOSEは未確認。接続そのものはDSSを追加せずローカル終了した。

### F4。書込の構造と確認済み範囲

`AS400FileImplRemote::write` はS38PUTM `0xd013` 全長22・形式0x51のDCLNAMに続け、同じ相関のS38BUF `0xd405`・形式3を送る。 `DDMObjectDataStream::getObjectS38BUF` はオープンで得た許容件数と間隔でレコードを並べ、固定本文を配置し、各間隔末尾の「そのファイルの形式群で最大のフィールド数」分をNULLマップに使う。非NULL0xf0、NULL0xf1。本文とNULLマップ間の余白は初期0。単一形式・3フィールド・本文9・間隔14・NULL開始11の合成入力を実ACSへ渡し、余白2バイトが0x00、マップが0xf0/0xf0/0xf1のレコードを2件得た。合成OPENの出力バッファ値は0でもこの生成は成立した。ACSの書込側は `getMaxNumberOfRecordsTransferred` と `getRecordIncrement` を参照する。 `getOutputBufferLength` は表示の取得に使われ、書込分割には使われない。元TypeScriptの「固定本文以後を一律NULL表として0xf0で埋める」と同じではない。ACSの読み取り側 `processReadReply` は応答で通知されたNULLマップ位置をレコード先頭からの相対値に使う。書込側の配置と合うかは肯定属性がないため新規実機では未確認。

書込肯定はACS `AS400FileImplRemote::write` で先頭 `0xd402`、追加のエラー応答なし。S38MSGRM上に特定のCPF/MCHエラーが見つからなかっただけでは肯定ではない。元TypeScriptの `sendBatch/drain` はその条件を区別せず後続を捨てていた。完全な確認を受けた送信バッチまで数え、それ以外のバッチ内の成功件数は応答から一律に判断できない。受付時のレコード数を `DDMS38IOFB` に持つが、同クラスを使うのはACSの読み取り経路。書込端でフィールドや件数が返るという新規実機の根拠はない。

### F5。型・既存利用範囲・再利用できるRust部品

元版 `record-layout.ts/encode.ts` の型は固定CHAR、SMALLINT／INTEGER／BIGINT、パックDECIMAL、ゾーンNUMERIC。可変長・日時等は未実装。 `column-meta.ts::fetchColumnLayout` はSQLの `QSYS2.SYSCOLUMNS` から宣言順、型、桁と位取り、NULL可否、列のCCSIDを取り、現在の `packages/server/src/host-upload.ts` の挿入準備でも使われる。元版のDDM本体は書込用のopen/write/writeAll/close。ACSのread、キー検索、位置、ロックの別経路があるが、元製品のDDM書き込みやカタログの準備からは呼ばれていない。Rustの列形式入力とアプリのカタログ読み取りは別責務にできる。

`Record::setField` のNULLでは、その型の既定値を本文に置き、NULLマップを別に更新する。実ACS合成は固定文字の空白、正符号の十進ゼロ、符号付き整数のビッグエンディアン。 `AS400PackedDecimal/AS400ZonedDecimal` は幅とF/Dの正負表示を持つ。合成 `12.34` パック4桁は `01234f`、 `-12.34` パック5桁 `01234d`、ゾーン5桁 `f0f1f2f3d4`、 `-0.00` のパックは `000f`。合成文字の `@` はCCSID273で `b5`、37で `7c`。混在CCSID939で `日本` は8バイト幅 `0e456245660f4040`。従って制御名を37に固定したときに変体文字が同じバイトになるという元版コメントは成立しない。ACSのシステムCCSIDと列ごとの明示CCSIDを分ける。 `AS400Text::toBytes` は当該列のcodecで変換した空白を詰める。元版の固定CHARは既存EBCDIC codecの範囲に限られ、Rust `StrictCodec::new` 自体にはUTF-8・UTF-16・純DBCSの別経路もある。Rustの `StrictCodec` は置換と切り詰めをせず、 `numeric::{Decimal,DecimalType}` の既存幅・精度・パック／ゾーン出力を利用できる。共有型が保持する負のゼロと、通常のACS BigDecimalで現れない負のゼロは境界を分けて扱う余地がある。

### F6。実機の範囲

`.env.verify` に専用物理ファイルの定義はない。新規実機ではACSの高位・直接とも、専用認証からローカル終了まで各2回、さらに別接続の不在ファイル読取り専用OPENまで各2回を確認した。正の属性、書き込み、書いた値の照会、エラー時の部分確定、ファイルの肯定終了、TLSと追加要素は未確認。書き込みのデータ形状と失敗後の取扱いは固定対向と合成ACSで検査する。

## 実装アンカー

- `crates/hostserver/src/client/bootstrap.rs::connect` のサインオン属性・ピア固定、 `transport.rs::open/open_pinned` のTCP・TLS・期限、 `ClientConfig`、 `auth::password_substitute` と `UserId`。DSSと20バイトの一般フレームは別に保つ。
- `numeric.rs::{Decimal,DecimalType}`、`crates/ebcdic/src/strict.rs::StrictCodec`、`program/names.rs::ObjectName`、`secret.rs::SecretBytes`。移行元は機能索引と実測の所在。
- `hostserver_program_probe`、 `scripts/hostserver-program-live.py` と閉じたレシート契約。専用シナリオの接続からローカル終了まで、合成対向と両OSに適用できる。

## designへの申し送り

専用DSSの物理入出力と会話、証明されたOPENと書込終端、レコードの型とNULL地図、複数件の確認済み／結果不明、ファイルと接続の閉鎖を個別に定める。相関・期限・上限と退役は共有の不変条件とする。専用実機は認証・不在の範囲を記録し、肯定の書込とレコード配置をそれに読み替えない。
