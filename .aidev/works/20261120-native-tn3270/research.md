# 調査 — IBM 3270端末のRust移植

## 調査目的

同梱ACSの3270実装を直接照合し、通常TN3270、基本TN3270E、IBM iで必要な処理と、画面・入力側の境界を確認する。既存のTypeScript実装は機能と既知事例の索引に使う。

## 調査対象

- 配布 `acsbundle.jar` 内 `plugins/emulator/acshod2.jar` の `ECLSession`、`ECLConnection`、`Telnet`、`ECLPS`、`ECLFieldList`、`tn3270/{Telnet3270E,NVT3270,PSNVT3270,DS3270,PS3270,QueryReply3270Constants}`。CFR出力はリポジトリ外。コードやコメントの表現は転記しない。
- 移行元 `packages/tn3270/src/{telnet,protocol,screen,session,trace,transport}`、既存の二つの対向ハーネス、旧作業 `20260815-tn3270-emulator`、`20260815-tn3270e-basic`、`20260818-tn3270-devname`、`20260818-tn3270-ibmi-keys`。
- 独立対向は同じローカルTCPで配布ACSと s3270 v4.1ga10 を使用。公開ホストではサインオン前にACSとホストが交わす構造を確認。 [IBMの3270データストリーム資料](https://www.ibm.com/docs/en/zos-basic-skills?topic=terminal-3270-data-stream) [IBM GA23-0059-0](https://www.bitsavers.org/pdf/ibm/3270/GA23-0059-0_3270_Data_Stream_Programmers_Reference_Jan1981.pdf)

## 判明した事実

### F1。基本TN3270とモデル

ACSの `ECLSession::loadPS` は通常3270の表示に `PSNVT3270` を読み込み、同クラスが `PS3270` を継承する。基本TN3270では `NVT3270::process_outbound` がBINARY/EOR成立によって3270のデータ受信とNVTを振り分ける。共通 `Telnet` はIACの二重化、EORとサブ交渉の状態を別に扱う。標準は24×80。モデル2・3・4・5の代替寸法は24×80・32×80・43×80・27×132。モデルと標準／代替状態は別で、ACS `DS3270::process3270DS` のErase/WriteとErase/Write Alternateで切り替わる。 [RFC 1576](https://www.rfc-editor.org/rfc/rfc1576)

配布ACSのモデル2は新規実機の2接続で `IBM-3278-2-E` と申告した。旧製品の既定 `IBM-3279-2-E` は別の選択で、同一の固定値ではない。 `Telnet3270E::Process_SB_TERMINAL_TYPE_SEND` には基本経路でLU名を `@` で連結する実装がある。旧実機記録ではIBM iの同じ経路にこの表記を使えず、NEW-ENVIRONの `DEVNAME` を使った。この作業の新規実機では装置指定を行っていない。 [実機の投影](verification/reference-observations.json)

配布ACSの固定対向ではTERMINAL-TYPE要求を省略し、双方BINARY/EORだけを交渉した。ACSは2回とも3270画面を表示した。この経路のs3270再現は検証条件を満たさなかった。

### F2。基本TN3270Eの境界

ACSは `SESSION_TN_ENHANCED` を設定した場合、`Telnet3270E` のoption 40を扱う。DEVICE-TYPEは `SEND`、`REQUEST`、`IS` または `REJECT`、LU指定は `CONNECT` で別に送る。FUNCTIONSは機能集合を交渉する。実ACS・s3270はともに最初は複数の任意機能を要求した。ローカル対向が空集合を再提案すると、両方とも空集合で合意して3270画面を表示した。両対向とも新規2回。BINARY・EORを別途交渉する電文は送っていない。旧製品で基本用のBINARY/EORをTN3270E成立の共通条件にしていたが、別途交渉を要求するとこの検証経路は成立しない。

DEVICE-TYPE ISを正しい型名だけにし、CONNECTを省いた固定対向でも、ACSはFUNCTIONSを進めて画面を表示した。T2独立点検を受けて新規2回を追加確認した。

RFC 2355の基本は空集合の合意、5バイトヘッダー、`3270-DATA` と `NVT-DATA`、未使用フラグ／順序番号。ACSのNVT経路は `NVT3270`、`PSNVT3270` とTN3270Eデータ種別を通す。新規のローカル対向で確認した内容は基本交渉と3270-DATAの表示。NVT遷移、異常・拒否、送信時の順序は本体タスクの固定対向に残す。 [RFC 2355](https://www.rfc-editor.org/rfc/rfc2355) [対向の結果](verification/reference-observations.json)

### F3。IBM iの環境と現在の実機観測

平文TCPで指定実機の初期画面に配布ACS直接2回、同じACSをワイヤ観測付きで2回、s3270直接2回到達した。新しい接続ごとに資格情報・AID・業務入力を送らず閉じた。ACSの結果は24×80、13欄、表示可・非表示の入力欄あり、入力可、ローカル閉鎖。s3270では通常3270、24×80、入力可能な画面と固定のユーザー・パスワードラベル、切断の完了を確認した。初回の見出し文字列による条件は画面を認識できず、固定ラベルと欄形状でやり直した。文字列や画面データは保存していない。

観測付き2接続ではホストがNEW-ENVIRON、TERMINAL-TYPE、両方向EOR/BINARYを交渉し、option 40を提示しなかった。ACSのNEW-ENVIRON ISでは認識対象名のうち `IBMELF` を検出し、`KBDTYPE/CODEPAGE/CHARSET/DEVNAME` は検出しなかった。この設定ではホストの既定で初期画面を表示できた。 `Telnet::Process_SB_NEW_ENVIRONMENT_SEND` の通常3270側は汎用およびExpress Logon用の名を処理する。既存製品のIBM i向けCCSID申告は明示経路であり、RFC 4777はKBDTYPEとCODEPAGE・CHARSETの組を定義する。option 39自体は汎用なので、観測だけで相手のOSやFキーの意味を確定できない。別CCSIDでの認証、日本語実機、装置指定の再測は未確認。 [RFC 1572](https://www.rfc-editor.org/rfc/rfc1572) [RFC 4777](https://www.rfc-editor.org/rfc/rfc4777) [実機の投影](verification/reference-observations.json)

### F4。書込み・構造化フィールド・Query

`DS3270::process3270DS` はSNA系とEBCDIC系のコマンドを認識し、WCCのリセット／解除とErase/Writeの画面変更を別処理する。12ビットのコード化アドレスと14ビットの2バイトアドレス、SBA、SF、SFE、SA、MF、IC、PT、RA、EUA、GEの読み取りを持つ。範囲外アドレスは画面に適用できない。基本属性はデータ桁ひとつを占め、カーソルと次の入力先は別の状態。この作業が扱う書込み・読み取り命令は8系統。Read PartitionのQuery／Query List、Outbound 3270DS、Set Reply Mode、Erase/Resetの適用範囲は既存TSとACSで個別に確認する。

関連する合成ACSの2経路では、アドレス `c6 40` と `01 80` をそれぞれ送って同じ桁384に表示した（0始まり）。14ビットは先頭下位6ビットに第2バイトの8ビット全部を連結する。旧 `protocol/address.ts` の14ビット解釈は6ビットずつをつなぐため、この例を64にしてしまう。

T2のnative平文2経路でも最初のQueryを確認し、パーティション255、宣言LLは0（残り全体を使った有効長5）だった。 [nativeワイヤ結果](verification/native-wire-initial.json)

実機で最初のホストレコードはSNAのWSF `0x11`、Read Partition `0x01` のQuery操作 `0x02`。ACSは `0x88` の構造化応答を返した。続いて同じWSFにOutbound 3270DS `0x40`（内部Erase/Write `0xf5`）とSet Reply Mode `0x09` が並んだ。 `DS3270::{set3270ReplyCodes,newreply_send_internal}` に選択と長さの根拠があり、SBCSの実測応答は158バイト、種別順は `81,84,85,86,87,88,95,99,a6,80`。ACSが持つ全能力の一括申告を製品の実装範囲とはみなさない。既存のQuery Replyで色・ハイライト・代替寸法・日本語文字セットが必要。Reply Modeは既存TSで受信実装があるため、元のコメントだけで能力を判断しない。 [実機の投影](verification/reference-observations.json)

合成固定対向の配布ACSを各条件2回ずつ観測した。通常Writeの先頭は前レコードの書込み末尾102でなく現カーソル100で、`PS3270::setDefaultSBA` と一致する。PTは直前が普通のデータなら次の欄へ移るまでに元欄の残りをヌルにする。同じケースでRAのGEは指定した4桁で描画用符号を出した。

EAUの新規2回は入力を解錠し、カーソルを0に戻し、保護されないデータだけを消した。Read Bufferを追加した別の新規2回ではカーソル0と、欄3件すべてのMDT保持を確認した。 `PS3270::eraseUnprotectedTo` が欄索引の最終位置を初期化した後、`DS3270::process3270DS` がタグ消去と最初の欄の検索を呼ぶ順序と整合する。WriteのWCCによるMDT要求とは別の処理とする。

モデル5の外側EWAで27×132にした後、Outbound 3270DS内の標準EWを送ると27×132のままだった。別の新規2回で拡張欄応答を指定してからリセットビット付きの入れ子EWを送った場合、Read Bufferの最初のオーダーはSFEだった。 `DS3270::processWCC` と `process3270DS` はWSF内と外側を分ける。Rustは未知の正しい長さのWSFを飛ばし、壊れたレコードの影響は一括で破棄する。 [合成データストリームの結果](verification/reference-datastream.json) [IBM GA23-0059-0](https://www.bitsavers.org/pdf/ibm/3270/GA23-0059-0_3270_Data_Stream_Programmers_Reference_Jan1981.pdf)

正式レビュー後、配布ACSの CCSID 939 を固定対向に接続し、RAの8ケースを各2回確認した。SOの後は混在欄でもDBCS対と全角の制御値の両バイトを消費する。SIまたは次の欄を越えた後は1バイトに戻る。単独のNULと次のSBA、奇数桁のRAの末尾対と次の命令の位置をそれぞれRead Bufferの物理値で確認した。CodePageの65,536通りの判定をコードページごとに別に2回照合した。全角空白を除くと先頭は930・939で0x41〜0x7f、1399で0x41〜0xfe。両者を分けるB3 42をSA、SFE、混在の固定対向でも各2回確認した。 [正式レビューのACS固定対向](verification/reference-review-boundaries.json)

### F5。画面・DBCS・編集

`PS3270::{writeAttribute,getFieldAttribute,getNextFieldPos,getFieldEndPos}` は画面の属性位置と回り込みから欄を求める。 `PS3270::{IsDBCSChar,IsInDBCSSubfield,setAttributeForDBCSWrite,setTextDBCS,entryAssist_generatedDBCSSOSI}` は文字属性とDBCSの文脈を参照する。既存実装が集めた独立例は、SO/SI区間、SFEの文字セットで指定された欄全体、SA指定の連続区間、行またぎの対、混在入力用のInput Control、純DBCS入力を含む。対の所有を行単位でリセットすると行をまたぐ例が壊れる。生バイトと表示上のセルは別情報で、非表示欄の秘匿は画面投影と診断の境界で必要。ACSの数値チェックには設定による分岐があり、既存実機で許可される文字の狭窄を推測で追加しない。

固定対向の配布ACS（CCSID 939、新規2回）に合成画面を送り、SO/SIの行末をまたぐ対、SFE文字セットの欄、SA文字セットの並びでそれぞれ `45 62` が「日」になった。ECLテキスト面は対の各桁に同じUnicode値を返す。描画側のスナップショットには先頭桁の文字と後続桁の位置を渡す。画面終端の回り込みと途中破損はRustの合成回帰試験で確認する。 [画面の合成測定](verification/reference-screen-projection.json)

配布ACSの `DS3270::process3270DS` は通常のGEをテキスト面の描画用符号にし、`ScreenText::HODDrawChars` は専用の `APL3270` を使う。GEの192コードを新規2回送ると、下左角 `c4` と上左角 `c5` は同じテキスト面符号になる。その符号を実物の8×16 APL3270 rasterで描くと両方の画素が一致した。s3270の独立した固定対向は、同じ192コードを新規2回表示し、両角を別のUnicode値で返した。RustはこのUnicode表を全192桁で照合し、送受信上のGEの元バイトも保持する。 [画面の合成測定](verification/reference-screen-projection.json) [IBM GA27-2837-5](https://bitsavers.org/pdf/ibm/3270/GA27-2837-5_3270_Character_Set_Reference_Sep1983.pdf)

配布ACSの固定対向でDUPとField Markを送った2回は、ECLの公開読取りが制御符号28・30、既定の内部描画面が `*`・`;` を返した。Rustは既定の表示記号を採り、元のコードはホスト応答用に保持する。 `PS3270::getParameter` の既定色に必要な欄の保護状態も投影へ渡す。 [画面の合成測定](verification/reference-screen-projection.json)

旧 `session.ts` の移動、文字単位入力、挿入、後退、消去、削除、EOF消去、DUP、Field Markは別操作。既存の部分入力は、収まった文字まで確定し失敗文字の位置を返す。画面位置、欄保護、DBCS対とシフト境界、MDT、ロックを両方の参照対向で比較する。 `crates/ebcdic` は既存CCSIDと厳密・混在変換を所有する。グラフィックエスケープは別文字集合で、通常EBCDICだけでは足りない。

配布ACSの同じSBCS固定対向で左矢印、Backspace、Delete、Erase EOF、Erase Inputを新規各2回測定した。左矢印は桁の移動、Backspaceは手前の文字を消して後続を詰め、Deleteは現在の文字を消して後続を詰めた。 `PS3270::processBackspaceKey` から `entryAssist_generatedDBCSSOSI` を通ることとも一致する。旧s3270のBackspaceを移動だけとする挙動は左矢印で提供する。

CCSID 939の混在欄6桁では、新規2回とも3文字のうち2文字とSO/SIが残った。ACSはこの試行後に次欄へ移動し、RustのAPIは適用済み2文字を返して残りの失敗を通知し、最後に確定した位置を維持する。純DBCS欄のDUPとField Markは各2回で `00 1c`・`00 1e` の2桁を使い、内部表示は全角の `＊`・`；`、Enter応答は非ゼロ桁のみだった。Rustも同じ2桁と返信を使う。 [編集操作の合成測定](verification/reference-editor.json)

ACSの合成欄でSA、SFE、GE由来のAPL桁へ半角・全角を上書きまたは挿入するケースを各2回確認した。半角は正常文字になり、全角はSO・対・SIとなる。挿入された文字は以前のAPL属性を受け継がず、移動した元の文字にはAPLが残る。応答の別観測でも通常入力のバイトにGEが付かなかった。Rustは元のSFEを残すため、APLの親欄を上書きした桁には明示的な基本セットを持たせる。

### F6。読み取り・AID・IBM iのキー

ACS `DS3270::process3270DS` でRead Buffer、Read Modified、Read Modified Allは異なる転送モードへ入る。 `sendAid` はEnterなど通常応答、Clear・PAの短い経路、行や欄を伴う応答を分ける。 `sendData` はIACの二重化とEORを付ける。旧製品はField／Extended Field／Characterの3応答モードを保持し、文字モードでは指定属性を使う。Erase/WriteにWCC Resetがあると既定へ戻ることを旧独立対向で観測した。`DS3270::sendAll` のRMAと通常変更欄転送はどちらもMDTを持つ欄を選ぶ。PA/Clear後のRMは短形式だが、RMAは同じ保持中AIDにカーソルと変更欄を続け、Read Bufferは全面と属性を返す。ACSの `processWCC` でRestoreは保持中AIDを0x60に戻し、EAUも同じ初期値へ戻す。旧 `e2e-rma-eau.test.ts` はs3270対向でPA1、RM、RMA、RB、EAU後の順を照合した。転送モード、NULL省略、属性とGE・DBCSの保持、WCCによる復帰は固定対向で送信内容まで照合する。

旧IBM i実測はF1〜F12にPA1と入力許可待ち、続くPF1〜PF12を使い、F13〜F24は対応するPFを使った。基本3270の通常PF操作は残り、IBM iのFキーはホスト固有操作。IBM iでのAttn・SysReq・Help・Printも旧実測から使用条件を確認する。この調査の実機では画面を読むところまでで、これらのキーや業務入力を送っていない。

配布ACSの固定対向で Query、指定リスト、同等リスト、Null、Query直後の通常RMを各2回観測した。通常の応答順はACSの実装に合わせ、Summaryは製品が実際に送れる記述子から生成する。指定リストに該当なしなら `0xff` のNullを返す。Query直後の通常RMは能力を再送し、通常書込みが続けば状態を戻す。再送は `DS3270::reply_send` の順序を採る。CCSID 930・939・1399は各2回、文字セット記述子の両コードページと範囲を確認した。 [応答の合成測定](verification/reference-replies.json)

ACSのRead Buffer／Modified、拡張欄と文字の応答を各2回測定した。欄モードのSF、拡張のSFE、文字属性の順序は合成回帰の先頭域を実測と照合している。ACSは選択済み背景色と文字セットのSAを返信から落とす。同じデータでs3270を2回測定すると、背景色と文字セットの変化を保持した。Rustでは明示された属性を保持し、文字セットをSAで伝える桁へ重複したGEを付けない。個別GEは生バイトとともに返す。 [応答の合成測定](verification/reference-replies.json)

固定対向のACSにPA1とClearを入力して各2回読み取った。AID送信と直後のRMは1バイト、RMAは保持AIDと両アドレス桁を含み、PA1の時だけ変更された欄が続いた。RBも保持AIDを返し、EAU後は `0x60` に戻った。 [応答の合成測定](verification/reference-replies.json)

Linuxでコンパイル済みのnative探針を空PATHから新規2回起動し、指定実機に能力応答130バイトを返して匿名初期画面まで進んだ。24×80、物理属性12桁、固定ラベルと非表示の入力欄、ローカル終了を検査した。ACSの欄一覧13件との数の違いは、ACSの物理属性を数えた新規2回も12桁だったことで解消した。初期プロトコルと投影を確認した範囲で、ログイン、GUI、Windowsの実機接続は後工程。 [応答と初期画面の結果](verification/reference-replies.json)

### F7。I/Oと検証の単位

移植先の `crates/base` はnative DNS、ドメイン誤りと共有の文字処理を提供する。 `crates/tn5250` はpureと任意 `client` featureを分け、TCP/TLS、期限、低いエラー露出、合成再生の運用例を持つ。兄弟の3270・5250は端末状態やプロトコルの相互依存を作らない。共通化は所有元と利用箇所を確認してから行う。Rustの新規試験は実機の生データと旧形式の読み込みに依存せず、既知の事実を合成する。ローカルの固定対向はBINARY・EOR独立のTN3270E、両系列の命令、異常系を確かめられる。新規実機はOSごとに範囲を分けて記録する。

T7の公開接続では、同じRustセッションを平文TCPと、既存の合成CAによる検証付きTLSで実行した。固定対向はQueryと画面、入力のバイト列、ホスト解錠、切断の順を確認した。OSのリゾルバーと同じTLS名を使うlocalhost経路、異なるCAと名前の拒否、ネゴシエーション／TLSの期限、途中EOFを別々に検査した。Keepaliveは明示された idle 間隔でだけ有効にする。

ネットワークの前段が失敗したときは送信なしを返す。TCPまたはTLSへの書込みが始まった後の失敗・期限・取消は送達不明で接続を退役する。接続開始中と確立後とも、壊れたレコードより前の確定済みイベントをエラーに含める。第2段PFは純粋セッションの期限を送信にも持ち、別の応答で待たされても期限後には書き始めない。保有したNVTバッファもイベント予算に含める。 [固定対向の試験](../../../crates/tn3270/src/client/tests.rs)

T8では公開接続の検証バイナリをLinuxとWindowsネイティブで空のPATHから起動した。指定ホストの平文初期画面に各2回新規接続し、24×80と物理属性12桁、固定ラベルと各行の表示可・非表示の入力欄、キー未送信とローカル終了を確認した。初回の厳密化はラベル後に補足語がある画面を拒否した。別の直接ソケットと純粋投影の経路で新規2回、コロンの手前に補足語が続くことを確認して検査を修正した。補足語、保護属性、区切り後の別文字を分けて合成した。 [native実機と契約の結果](verification/native-probe.json)

## 未確認

正のTN3270Eの実ホスト、他の機種・コードページ、日本語の新規実機、実TLS、指定装置とキーの新規実機結果は未確認。元の実機捕捉はその時点の証拠として扱い、この作業の実測として数えない。
