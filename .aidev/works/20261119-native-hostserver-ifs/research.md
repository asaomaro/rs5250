# 調査 — IBM i IFSの操作

## 調査事項

- Q1。認証後のFileサービスは、どのデータストリーム水準とCCSID、ブロック上限を交渉するか。
- Q2。一覧・属性・再開・不在は、どの応答と組み合わせで確定するか。
- Q3。開設、バイト読み取りと末尾、書き込み、閉鎖では、ハンドルと進展をどう区別するか。
- Q4。文字データのCCSIDと、ディレクトリー作成・削除・改名の要求をどこで扱うか。
- Q5。既存のRust所有境界を利用できる箇所と、実機検証できる範囲はどこか。

## 判明した事実

### F1。認証とFileサービスの交渉

ACS配布の `acsbundle.jar` 内 `jt400.jar` の `IFSFileDescriptorImplRemote::{connect,exchangeServerAttributes}` はFileサービスを取得し、現行VRMではデータストリーム水準16、候補CCSID 1200・13488・61952、GMT使用、POSIX errno指定なし、パターン値2、要求側の最大ブロック-1を初期要求として提示する。古いVRMは8、2、0へ分岐する。 `IFSExchangeAttrReq` の要求IDは `0x0016`、応答は `IFSExchangeAttrRep` の `0x8009`。テンプレートは10バイト。チェーン指示、データストリーム水準、フラグ、ブロック上限、候補・選択CCSIDのCP10が続く。外側の20バイトヘッダーはFileサービス `0xe002`。

認証ユーザーを照合したACSの高位APIと直接要求の各2回で、Fileの交渉は水準24、CCSID 1200、ブロック上限1,073,741,824、フラグ0だった。要求した水準16と返された24は異なる。ブロック上限は相手側の許容値。Rustの設定済み容量を引き上げられる値ではない。 `verification/acs-ifs-own-list.json`

### F2。パス、一覧と属性

`IFSFile::listFiles0` は指定ディレクトリーとパターンを結合し、`IFSFileImplRemote::listDirectoryDetails` は名前が `.`、`..` の行を除く。単一属性の `getAttributeSetFromServer` はパス入力の結果が1行のときだけその属性を使う。受理したホスト名は、交渉したCCSIDで符号化される。名前の境界はLLで表す。 `IFSListAttrsReq` のID `0x000a` はテンプレート20、パスCP2、再開ID CP14（4バイト）または再開名CP7、最大取得件数は16ビット。既定の未制限要求は65535、ソートを要求するビットは属性水準欄の0x80。正の最大件数を指定して応答グループを小さくできる。

`IFSListAttrsRep` のID `0x8005`。テンプレート後のCP2は名前。作成・変更・アクセス日時は絶対位置22・30・38から各8バイト、サイズの旧32ビット欄は46、属性ビットは50、種別は54、4バイト再開IDは77、大きいサイズは81。ACSのサイズ解釈は水準8を境に切替え、特殊水準62708では旧欄を使用する。時刻は `IFSDataStream::getDate` の秒とマイクロ秒。リンクフラグ、ファイルシステム種別と固定属性は別の情報源。種別には通常ファイル1、ディレクトリー2、リンク3、IBM iオブジェクト4とデバイス等がある。 `IFSListAttrsRep::{getName,getSize,getObjectType,getRestartID,isSymbolicLink,getFileSystemType}`

### F3。一覧の終端と再開の実測

`IFSDataStream::isEndOfChain` はテンプレート先頭のビット1を検査し、`IFSFileDescriptorImplRemote::listAttributes` は同じ相関で受け続ける。成功・上限・不在の汎用 `0x8001` はテンプレート4で、戻り値は先頭のチェーン欄に続く2バイト。RC2はファイル不在、3はパス不在、18は一覧末尾。ACSは0・18・2・3を異常なしの分岐に含めるため、公開側では用途に合わせて結果を識別する必要がある。

実機でユーザープロファイルのホームディレクトリーと対象パスの所有者、ディレクトリー種別、リンクでない状態を別に照合した。高位API・直接要求を各2回。単一属性は同じ相関の `0x8005` 1件と末尾RC18。 `0x8005` のテンプレート93、チェーン1に対し、汎用終端はテンプレート4、チェーン0だった。正の件数上限を指定した一覧では、取得した行の後にRC0で終端した。直接要求で1行の再開IDをCP14で送ると、同じディレクトリーの次の1行が取得でき、先の行と異なった。同じホーム内で選んだ不在名は両経路でRC2、行0だった。 `verification/acs-ifs-own-list.json`

### F4。開設、読み取りと閉鎖

`IFSOpenReq` は `0x0002`、水準16未満はテンプレート36、16以上は44。名前CCSIDは22、作業ディレクトリーハンドル指定は24、データCCSIDは28、アクセスは30、共有は32、変換は34、既存／不在時の方針は36。パスはCP2。 `IFSFileInputStreamImplRemote::open` はアクセス1、変換0、方針8（既存のみ開く）。 `IFSOpenRep` の `0x8002` は受理時のハンドルが位置22、サイズの旧欄62・64ビット欄89、水準16を境に選ぶ。拒否は `IFSReturnCodeRep` の `0x8001`。不在を確認した同じ対象への読み取り専用OPENは、ACS高位・直接の新規各2回で44バイトの要求テンプレート、RC2とCP無しの拒否だった。資源の受理や続く本文要求は発生しなかった。 `verification/acs-ifs-own-list.json`

`IFSReadReq` は `0x0003`、水準16未満はテンプレート22で位置30の32ビット相対位置、16以上はテンプレート38で旧欄をゼロにし位置50の64ビット相対位置を使う。長さは34、先読みは38。 `DataStream::{set64bit,get64bit}` が呼ぶ `BinaryConverter::{longToByteArray,byteArrayToLong}` は上位バイトから配置する。 `IFSDataStreamReq::setData(long)` の別処理は下位バイトから置くが、READとWRITEの64ビット位置は `set64bit` を使う。

`IFSReadRep` は `0x8003`。テンプレートの後ろ、位置24のLLから6を引くと本文長、本文は位置30。 `IFSFileDescriptorImplRemote::read` は同じ相関のチェーンを読み、空のREAD応答またはRC22でEOFとする。短い正の応答は本文進展として扱う。汎用RC0を受けても本文進展なしなら、呼び出し側が予算を管理する必要がある。 `IFSCloseReq` は `0x0009` テンプレート21。 `IFSCloseRep` `0x8004` と汎用応答のRC0を `IFSFileDescriptorImplRemote::close` が受理する。未確認のハンドルを閉鎖したと扱えない。

既存のプロジェクト検証ファイルのパスを移行元の調査から辿った。プロフィールと親の所有・非リンク、ファイルの所有と種別・非リンク、1〜32バイトの範囲を実機で確認した。ACS高位と直接の各2回で、開設 `0x8002` のテンプレート77、本文 `0x8003` のテンプレート4・CP5と同じCPの空EOF、閉鎖 `0x8004` のテンプレート8・チェーン0・CPなしを観測した。 `IFSCloseRep::getReturnCode` は位置22を読み、汎用 `0x8001` のテンプレート4と専用テンプレートの長さは異なる。 `verification/acs-ifs-bounded-fixture.json`

### F5。書き込み、作成と名前変更

`IFSOpenReq` の方針は1が未存在なら作成・既存なら開く、2が未存在なら作成・既存なら置換、4が未存在の新規専用、8が存在するものを開く、16が存在するものを置換。 `IFSFileImplRemote::createNewFile` はアクセス2・方針4。 `IFSFileOutputStreamImplRemote::open` は追記なら1、置換なら2を使う。こうしたOPENはWRITEを送る前にも対象を変更し得る。

`IFSWriteReq` `0x0004` は水準16未満でテンプレート18と位置30の32ビット相対位置、16以上でテンプレート34と位置46の64ビット相対位置を使う。データフラグ34、データCCSID 36、本文CP32。ACSの生データはCCSID 65535、書き込みフラグは通常2、強制ストレージ指定で3。 `IFSWriteRep` `0x800b` の位置22にRC、28に未書込バイト数。 `IFSFileDescriptorImplRemote::writeBytes` は要求長から未書込分を引き、進展を返して部分書込を失敗として伝える。汎用RC0から書込量は得られない。
 `createFileHandle(access, openOption)` の専用作成はデータCCSIDと共有欄が0で、`IFSFileOutputStreamImplRemote::open(int)` は明示した内容CCSIDをOPENへ渡す。 `writeBytes` は次のバイトが残る場合に要求のチェーン欄を1にする。 `IFSWriteRep` では未書込欄の前に従来サイズの欄があり、確認に必要な固定部分は12バイト。既存タグの変更と永続化を示す応答はこの経路では確認できていない。

`IFSCreateDirReq` `0x000d` はテンプレート8・CP1、 `IFSDeleteFileReq` `0x000c` はテンプレート8・CP2、 `IFSDeleteDirReq` `0x000e` はテンプレート10・CP1でフラグ0。 `IFSRenameReq` `0x000f` はテンプレート16、送信元CP3、宛先CP4、置換可否は位置34の値0または1。 `IFSFileImplRemote::renameTo` は置換不可を渡し、対応する汎用応答RC0を確認する。高位の `delete` は種別を試し直す経路を持つため、明示したファイル削除とディレクトリー削除の個別の要求は別々の意図として扱える。

### F6。文字コードとRust側の起点

`IFSFileInputStreamImplRemote::readText` は生の入力ストリームとファイルのCCSIDを `ConvTableReader` に渡す。 `IFSFileDescriptorImplRemote::getCCSID` にはLOOKUPとオブジェクト属性取得の経路がある。属性のOA2はCP15、 `IFSListAttrsRep::{getObjAttrs2,getCCSID}` はパス用CCSIDとは別のデータCCSIDを返す。旧版の `IfsConnection::readTextFile` は同じ取得ハンドルに属性要求を出す。この経路のRust実装にはOA2の境界確認と、ファイルのタグが確認できないときに明示した文字コードで扱う境界が必要になる。

`IFSListAttrsReq(handle, OA2, ...)` はテンプレート20、ハンドル22、作業ディレクトリー28、最大件数65535、属性レベル `0x44`。 `IFSObjAttrs2::determineCCSIDOffset` は交渉水準0で126、`0xf4f4` で142、それ以外で134を選ぶ。専用ファイルの高位取得と直接要求は各2回、`0x8005` のテンプレート8・チェーン0とCP15の160バイト構造体で完了した。高位経路では同じフレームのCP16も受信した。移行元 `20260723-ifs-ccsid-decode/research.md` F2の観測とも一致した。 `verification/acs-ifs-bounded-fixture.json`

Rustの `crates/ebcdic/src/strict.rs` の `StrictCodec` はUTF-8、UTF-16の対応CCSIDと既存のEBCDIC表に対し厳密な符号化・復号を提供する。Rustの `crates/hostserver/src/client/bootstrap.rs` と `handshake/mod.rs` は `Service::File` の認証・一般ハンドシェイクをすでに所有する。 `client/connection.rs` の `FramedConnection::{begin_exchange,close}` と `Exchange::{next_frame,finish}` は絶対期限・相関・連続応答と接続破棄を扱う。 `wire.rs` の `FrameView` は20バイトヘッダーとLL/CPを有界に走査する。 `SecretBytes` は明示借用と消去を支える。共通の `client/frame.rs::Budget::receive` は1要求64フレーム、受信32 MiBまでを認める。IFSのページには行の後に別の終端フレームがあるため、行上限にその1フレームを残す。

## 実装アンカー

| 対象 | アンカー |
|---|---|
| 認証済みFile接続の移譲・会話 | `crates/hostserver/src/client/connection.rs` の `Connection::into_print_parts`、`FramedConnection::begin_exchange`、`Exchange::next_frame` |
| 共通ヘッダー・LL/CP・秘匿 | `crates/hostserver/src/wire.rs` の `FrameView`、`encode_frame_into` と `secret.rs` の `SecretBytes` |
| IFS操作の参照位置 | ACSの `IFSFileDescriptorImplRemote`、`IFSFileImplRemote`、対応する `IFS*Req/Rep`。旧版の `packages/hostserver/src/ifs/ifs-{connection,datastream}.ts` |
| 文字コード | `crates/ebcdic/src/strict.rs` の `StrictCodec`。ACSの `IFSFileInputStreamImplRemote::readText`、`IFSListAttrsRep::getCCSID` |
| ビルド済み検証・両OSの子管理 | `crates/hostserver/examples/support/mod.rs`、`scripts/hostserver_verification.py`、`scripts/hostserver_program/process.py` |

## 設計への申し送り

- 同一相関の終端と、続き要求に使う再開IDは別。RC0は件数上限の応答にも出る。応答の順序と容量、再開の進展を区別する。
- 交渉の最大ブロックは大きく、現在の実機水準は24。受信・保持・読み書き要求のローカル上限が必要。
- 読取りではEOF・短い本文・不正進展を分ける。書込ではOPENの副作用、要求の送達、確定した書込範囲、閉鎖を個別に扱う。 `setData(long)` と、64ビット相対位置に使う `set64bit` を混同しない。
- 一覧・属性と既知の不在は許可された読み取り専用の実機で検証できた。現在の環境には事前に指定された検証専用ファイルがなく、固定済みのシステムファイル候補も所有者・種別の条件を満たさなかった。本文の正の実機観測、変更操作と実機TLSは未確認。本文や変更の固定対向の結果と区別して扱う。
