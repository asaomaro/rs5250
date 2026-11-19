# 調査 — IBM iのスプール一覧と本文取得

## 調査の問い

- Q1。ACSでスプールを絞り、安定した固定形式と完全な対象の識別子を得る入口はどれか。
- Q2。ネットワーク印刷サービスで、一般ホストの接続に続いて必要な初期属性・文字コード・終端は何か。
- Q3。本文、属性、応答待ち、応答、削除で共有する識別子と会話の関係は何か。
- Q4。実機で測れた範囲、SCS後段、未確認をどの境界で検証できるか。

## 判明した事実

### F1。使用したACS原典

配布物の `acsbundle.jar` の `lib/jt400.jar` からクラスを取り出し、CFRで `SpooledFileOpenList`、`SpooledFileList`、`OpenList`、`SpooledFileListItem`、`NPSystem`、`NPConversation`、`NPDataStream`、`NPCPIDSplF`、`SpooledFileImplRemote`、`PrintObjectImplRemote`、`PrintObjectInputStreamImplRemote` を直読した。クラス、逆コンパイル結果、Javaの調査器はリポジトリ外に保持した。移行元の `spool/` は機能と既知制約の照合に使った。

### F2。QGYのスプール一覧

ACSの `SpooledFileOpenList::callOpenListAPI` は `QSYS/QGYOLSPL`、QGYの状態・ページ・閉鎖を使う。ACSの別の高位クラス `SpooledFileList` はネットワーク印刷サービスの一覧を使う。前者は明示 `OSPL0300` で、基本的なフィルターの `OSPF0100` と任意の発行元システム・期間を含む `OSPF0200` を区別する。今回の対象に含まれる前者の単一指定は92バイト。4バイト件数とユーザー幅12、出力待ち行列幅20、書式10、利用者データ10、4バイト件数と状態幅12、4バイト件数と装置幅12。出力先全件では待ち行列名に `*ALL`、ライブラリー位置は空白。専用装置の追加条件は使わない。開設引数はレシーバー0、長さ0、一覧情報80、初期件数−1、ソート0、フィルター、修飾ジョブ26、形式8、ERRC。実機の直接経路で開設・取得・閉鎖のERRC全0、136バイトの行、閉鎖後の `GUI0001` を各2回測定した。[IBM i Open List of Spooled Files](https://www.ibm.com/docs/en/i/7.5.0?topic=q-open-list-spooled-files-qgyolspl)

同じ認証ユーザーを明示し、ACS高位と直接呼び出しを新規JVMで各2回実行した。各回は合計45、先頭2件が当該ユーザー。高位の `close()` は4回のうち高位2回で例外なく終了した。初回に `isOpen()` の戻りを閉鎖の根拠にしたところ、閉鎖直後にもtrueを返した。実ACS `OpenList::isOpen` はハンドルがnullまたは再開フラグ成立でtrueを返すことを確かめた。計測器の判定を閉鎖呼出しの完了へ修正し、遠隔の閉鎖根拠は直接経路の肯定応答と古いハンドルの拒否を採る。 `verification/acs-qgy-spool-list.json`

設計時の補足として、別の新規JVMで `*CURRENT` も同じ2経路各2回測った。明示プロファイル指定と合計・先頭行の所有検査・閉鎖が一致した。状態のフィルター文字列は返却数値の略称と違い、たとえば7の指定は `*MESSAGE`、9の指定は `*PRINTER`。 `*STD` は定形書式を選ぶ特別値。[IBM iの状態・書式フィールド](https://www.ibm.com/docs/en/i/7.5.0?topic=q-open-list-spooled-files-qgyolspl)

`OSPL0300` はジョブ名・ユーザー・6桁番号、ファイル名・番号、状態、作成日7桁と時刻6桁、作成元システム、利用者データ、書式、出力待ち行列とライブラリー、サイズと倍率、ページ、残り部数、優先順位を持つ。作成日時はジョブの現地時刻。ACSの `SpooledFileListItem` と直接経路の幅確認を境界に使う。[IBM i OSPL0300](https://www.ibm.com/docs/en/i/7.5.0?topic=q-open-list-spooled-files-qgyolspl)

### F3。NetPrintの会話と属性

NetPrintの要求と応答は `NPDataStream`。サービスIDは `0xe003`。要求IDはオブジェクト番号、対応する応答は上位ビットが立つ。20バイト共通ヘッダーの後に12バイトのテンプレートとLL/CPが続く。テンプレートの開始から0に操作ID、2に32ビットのフラグ、6に16ビットの戻り値、8に32ビットの予約領域。フラグの上位ビットが立っていれば後続あり。 `NPConversation::retrieveServerAttributes` はサービス対象8へ、CCSID属性138の取得、NLVの属性180の指定と取得、サービス版141とジョブ属性59・62・60の取得を順に行い、応答で得たCCSIDを後の文字列属性に使用する。NLV不使用の戻り28を専用に扱う。初期交渉とスプール本文のCCSIDは別の値であり、同じと推定しない。

実機で、ACSの高位 `SpooledFileList` と同じACSの `NPConversation` による直接属性取得を各2回実行した。ループバック中継はヘッダーとCP番号・幅のみ残し、認証とCP本文は保存していない。両経路で初期取引3組は同じ操作とCP幅、RC0、対応相関だった。直接取得の印刷サービスCCSIDは両回273。高位の自分の一覧では同一相関の45応答のうち44に後続ビットが立ち、最終1件は0だった。直接経路の初回はサービスの接続を先に確立しておらず接続例外で中止し、`connectService(PRINT)` を先行させて取り直した。 `verification/acs-netprint-bootstrap.json`

### F4。オブジェクトの識別と操作

ACSの `NPCPIDSplF` はファイル名104、番号105、ジョブ名59、ユーザー62、ジョブ番号60を持ち、完全な識別には作成元システム251、日付34、時刻110も持てる。 `SpooledFile` の完全修飾コンストラクターは作成日をCYYMMDD、時刻をHHMMSSとして受理する。移行元の5項目だけで別のスプールを指定できる状態を避ける根拠になる。

`PrintObjectInputStreamImplRemote` はスプール対象1に操作2で開設し、返るCP12のハンドルを保持する。選択側で属性184を `*YES` とし、さらに操作15で同じ識別子と属性125の要求により利用可能な長さを確認する。操作3では同じハンドルと要求バイト数125を送り、本文CPを受け取る。末尾は `RET_READ_EOF=19`（10進）、通常と部分は0と18（10進）を扱う。操作5はハンドルで閉鎖する。 `NPConversation::makeRequest` の共通戻り値の処理では18が受理分岐に載らないため、本文ループが書かれているだけでは実機の18受理を確認した扱いにしない。

`PrintObjectImplRemote::updateAttrs` は操作15、識別子と属性ID列、属性応答。 `SpooledFileImplRemote::retrieveMessage` は操作17でメッセージ属性とCP13のハンドルを受け、14（10進）は応答待ち無し。 `answerMessage` は操作18、メッセージハンドルと応答属性130。削除は操作10と対象ID。応答や削除の対象、自動再試行、はっきりした完了の判定は設計で明示する。 `getMessage` はID147・本文128・返信初期値130・種類142の文字列と重要度159の整数を利用する。属性ID列は `NPCPAttributeIDList::updateData` が昇順に書き、`answerMessage` はCP13、CP8の順に登録し、`NPDataStream::write` はCP番号の昇順に走査するので、実際の送信はCP8、CP13の順となる。`NPAttrString::set` は属性130の先頭が二重引用符なら入力を維持し、それ以外のASCII小文字を大文字にする。返信と削除の応答には診断CP8を登録する。

### F5。属性領域

実ACSの `NPCodePoint` で、IDはCP1、選択CP6、属性ID列CP7、属性値と診断CP8、データCP9、スプールハンドルCP12、メッセージハンドルCP13。 `NPCPAttributeIDList::updateData` は16ビット件数・要素幅2の後に16ビットIDを並べる。 `NPCPAttributeValue::{updateData,updateList}` には16ビット件数・要素幅12と、各行のID2・種別2・長さ4・変位4。変位はLL/CPの先頭を基準にする。種別3/4は4バイト整数、5/6はホスト文字コードと単一NUL終端の文字列（`NPAttrString`）。単一CCSID整数はCP8本文20バイト、4項目のサービス情報はCP8本文88バイトと実機で照合した。

### F6。SCSの後段

`ts5250_scs::ScsDecoder::with_limits` は本文の復号に選んだCCSIDと `ScsLimits` を受け付け、`decode_with_status` はページと復号状態を返す。入力完了や印刷サービスのハンドル閉鎖はこの関数から決められない。NetPrint側の受信予算・EOF・閉鎖結果とSCS側の予算・警告は別の根拠を持つ。 `crates/scs/src/decoder.rs`

### F7。自分のスプールでの反復実機

明示した認証ユーザーの一覧から1件を選び、完全修飾IDとSCS属性を照合してから読み取り専用で接続した。高位 `SpooledFile` と直接 `NPConversation` をそれぞれ新規JVMで2回行い、ネットワーク上の応答形状も採った。両経路で作成ジョブCCSID・利用可能バイト数の属性があり、明示した応答待ち問い合わせは14でCP無しだった。開設RC0ではCP12を9バイト受け、同じ会話で閉鎖RC0だった。本文READのRC0とEOFのRC19は、両経路の2反復でフラグ `0x40000000` を持った。ACS `NPDataStream::isLastReply` が後続判定に用いる上位ビットは立たなかった。

利用可能バイト数を相対移動へ渡した計測では、初回に末尾だと仮定したが1バイトが返った。新規接続で2経路各2回を取り直し、移動がRC0でも直後の3回がそれぞれ1バイトのデータで、EOFは現れなかった。この余分な移動経路の原因は未確定。別に先頭から4096バイトを要求すると、3597バイトの短いCP9がRC0で返り、次の要求がCP無しの19だった。両経路各2回で一致した。取得長、短い受信、属性値をEOFの根拠にしない。本文はメモリ内の受信に限り、数値・CPと状態のみを保存した。 `verification/acs-netprint-spool-read.json`

開ける範囲の実機で18、応答待ちメッセージの正のハンドル、応答、削除、実機TLSは未確認。試験に使った既存スプールは読み取り専用。正の応答待ちや副作用は計測の目的で作っていない。

## 実装アンカー

| 対象 | 入口 |
|---|---|
| QGYの開設と行 | `crates/hostserver/src/lists/wire.rs` の `Request`・`Info`、`client/command/lists.rs` の `query_list`・`ListOperation` |
| Printの認証・ポートと接続 | `crates/hostserver/src/portmap.rs` の `as-netprt`、`client/connection.rs` の `Service::Print` とサービスの所有移譲、`client/frame.rs` の完全フレーム |
| ACSの印刷会話と状態 | `NPSystem::getConversation`、`NPConversation::retrieveServerAttributes`、`NPDataStream::{write,isLastReply,readAfterHeader}` |
| 本文・メッセージ・削除 | `PrintObjectInputStreamImplRemote::{createPrintObjectInputStream,read,close,retrieveNumberOfBytes}`、`SpooledFileImplRemote::{retrieveMessage,answerMessage,delete}`、`PrintObjectImplRemote::updateAttrs` |
| SCSのRust利用 | `crates/scs/src/decoder.rs` のdecoderと `model.rs` の `ScsLimits`、既存のTN5250プリンターからの利用 |
