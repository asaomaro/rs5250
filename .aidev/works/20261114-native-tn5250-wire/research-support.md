# 内部調査: wire周辺のpure契約索引

移行元 `/workspaces/ts5250` の指定9モジュールと対応試験を直読した結果。以下の `packages/...:行` は移行元を指す。ACS・他外部原典の新規照合、実機接続、元ファイル変更、試験実行は行っていない。元コメントにあるACS/実測の説明は**移行元が記録した根拠**であって、今回の独立再確認ではない。telnet本体/transportの全体調査は別担当。

## 公開入口と所有境界

- root公開: AID変換2関数/型は `packages/tn5250/src/index.ts:80`、端末タイプ3関数は同`:98`、GDS parse/buildと型は同`:110`。`printerDeclaration`・ByteReader/Writer・装置名生成・NVT変換・起動応答parseは当該モジュールexportであり、このroot入口の再輸出とは区別する。
- browser公開は `packages/tn5250/src/browser.ts:74` のisDbcsCcsidと同`:76` のknownStartupCodes/成功集合。起動コード一覧をcodecなしで読む分離意図が `telnet/startup-codes.ts:1` にある。Rustで語彙一覧のために巨大codec表を複製する理由はない。
- 端末タイプのDBCS集合はwire申告用の6個で、pure DBCS codec全般の可否判定ではない。baseのdeviceEnvとEBCDICのcodec factoryも別所有である。

## 装置名: stateとUTF-16を落とさない

根拠は `packages/tn5250/src/telnet/device-name.ts:20` (外部値の型)、`:46` (symbol判定)、`:51` (upper)、`:56` (plain suffix)、`:70` (generator)、`:97` (canRetry)、`:110` (展開全体)。

- `%` はS/P、`*` はsession名の先頭**UTF-16 2unit**、空ならA、単一ASCII小文字だけ先頭0。sessionはconstructor時snapshot (`:84–88`)。装置名は展開後にJS全体uppercaseしU+0130をIにする。uppercase後の10unit再切詰めは無い。
- 記号なしは元文字列をそのままuppercaseし、10unit制限で切らない。plain retryは別のPJ拡張。`nextDeviceName` は末尾ASCII数字をJS Numberで+1して元桁幅へpad、幅増加ならNone、数字なしなら元length<10の時だけ2追加。既に長い数値suffix・Number精度/指数表記は通常装置名と同一視しない。
- `&` が一つでもあると、通常literalは落ちる。既知keywordはcase insensitive、未知`&`はそのunitだけ落ちる（後続文字も通常literalなので落ちる）。roomは出力長でなく**元パターンunit位置**と残symbol数から計算する (`:176–190`)。`+`は以降の切取りを左側へしroomに1加算する。
- `=`はnext呼出ごと進む。canRetryは進めず状態を見る。複数`=`のrandomは初回展開のみ1回、2個はfloor(r×1295)、3個以上はfloor(r×46655)。基数の全組数1296/46656への変更は原版差。低位が先の`=`に出る一方、残symbol数（`%*+`含む）で桁溢れ分岐する。単純な通常base36文字列への置換では再現しない。
- exhaustedでもnext自体を禁止しない。canRetry=falseは呼出制御の情報。plain retryの5回もcanRetryによる上限で、next内で5回を強制停止しない。missing外部値/周回ではpatternそのものを返し、最後にuppercaseする。
- JSはsymbol計数でfor-of、実展開でunit index/sliceを使う。Rust char列だけでは補助文字/孤立surrogateの長さと切断が変わる。大文字化（展開するß等も含む）、孤立unit、upper後長さ、負roomのJS slice、random/startIndex宣言外値は、通常typed契約とJS観測範囲を分けて設計する必要がある。env objectは原版では参照保持なのでsession以外の後続変異も観測可能（Rust側snapshot/liveの判断事項）。

既存試験 `test/device-name.test.ts:11,25,60,86,97` はplain、各記号、missing値、36回枯渇、2桁固定乱数、plain5回、suffix幅を持つ。3桁以上の周回・10unit境界/記号が幅外・複合残symbol・全Unicode/変異env/random例外はこの試験の直接被覆としては見当たらない。

## NVT:文字列表示器ではなくWTD合成

`packages/tn5250/src/telnet/nvt-text.ts:22` は固定95byte ASCII→EBCDIC表、`:37` が入力byte/cursor/cols/rowsからWTD生成。セッションcodec37のencodeで代替すると記号5字が変わる（元コメント`:20`）。

- 毎call ESC/WTD/CC1=0/CC2=8と開始SBA、pos=0なら空白+同じSBA、末尾ICを出す。空入力/無視byteだけでも空出力にはならない。cursorを破壊更新し、最後もsize剰余にする。
- ASCII20–7Eだけ印字、BSは負位置を許す。addrはJS剰余（負の符号を保持）・trunc・最終byteマスク。先頭BSのSBAは1,0であり、RustのEuclidean剰余で最終行最終桁へ直さない。
- ENQ05は最低1spaceを書き通算位置が8の倍数まで、HT09は無視。LF/VT/FFは桁を保って次行へ循環し、その行全colsをblankにする。CRは行頭。通常byteを積んだ途中に自動SBAを挿入しないため、cursor剰余だけの模倣と実際のWTD適用結果は別に確認する。
- 有効画面寸法の型/上限はこの関数内に無い。0/負/小数寸法・巨大input/繰返しLFのO(input×cols)出力、cursorのNaN/無限は原版JS実行域の問題。Rustではchecked積・最大出力・signed cursorとtyped拒否範囲を明示する候補。

`test/nvt-text.test.ts:18` は7 pure例（初回/続き/CRLF/wrap/ENQ/BS/画面末尾）、`:70` はtelnet切替、`:132` はsessionバナーと後続startup。全256byte/全95table・VT/FF独立・空入力・複数chunk同値性は追加保存契約の候補（呼出単位のWTD差は残す）。

## 起動応答: parse、既知性、セッション採用は別

- `packages/tn5250/src/telnet/startup-record.ts:49`: at=6+record[6]、codeはat+5から4byteを**常にCP037**でdecode、`^[A-Z0-9]\d{3}$`だけで候補を返す。LL/GDS type/flags/opcodeは検査しない。record[6]不在のfallback4はあるが短さ検査で結果Noneになる。
- codeがあっても全name領域(at+27)未満なら**両名とも空**。systemだけ8byte揃う場合もsystem単独は返さない。fullならsystem8/device10、末尾のbyte00/40だけを先に除去する (`:70`)。先頭spaceや内部NULは保持し、Unicode trimではない。
- `telnet/startup-codes.ts:13` 成功はI901/I902/I906。辞書29コードは意味を返し、unknownの既定は `unknown startup response` (`:58`)。knownStartupCodesのJS Object.keys順は数字キー昇順→非数値キー挿入順で、source記載順と異なる。`in`/通常objectによるprototype名の混入はJS宣言外の一般文字列観測として切り分ける候補 (`:76`)。
- display `session/session.ts:925–951` は最初のrecordだけを候補化し、knownまたは非空deviceを採用する。unknown+deviceは食べるがunknown+emptyは通常streamへ。8902+retry可ならfirstRecordへ戻す。printer `session/printer-session.ts:318–339` はparse結果から成功集合で判定し、parseNone/unknownも拒否経路。shared pure parserへsession別policyを埋め込まない。
- I906の装置名保持は元コメントで情報保持差とされ、実機の見え方は未確認 (`startup-codes.ts:8–11`)。ACSの結果として再断定しない。

`test/startup-record.test.ts:26,97` は名前/CP037$/短code/通常stream/既知4追加/意味、`test/startup-reject.test.ts:88,101,246,365` はknown・未知有無・8902retry・close/timeout・930$/失敗理由を検証する。名領域境界全位置・LL不一致でも候補になること・任意code形・辞書全件/順序は追加候補。既存の実機由来fixture本文/識別子をそのまま新契約へ複写せず、合成値へ置く。

## 端末申告 / AID

- `packages/tn5250/src/session/terminal-type.ts:17`: DBCS集合930/939/1399/931/5035/5026。表示DBCSは両sizeとも5555-C01、その他は27x132なら3477-FC/他は3179-2。pure300/16684もこの集合には無い。codec可否と統合しない。
- printer type (`:38`) はDBCSかつHPT無しで5553-B01、他3812-1。宣言 (`:57`) は**undefinedのみ**HPT無しで、空stringはHPTあり。HPT機種は最初underscore手前（先頭underscoreなら空）。変数順・value欠落・raw=[ENV_ESC,00]を区別する。name-only IBMFORMFEEDを消さず、trayを文字列"00"にしない。DEVNAME/資格情報はこの関数外。
- `test/terminal-wide.test.ts:6` と `test/telnet-printer.test.ts:58` に対応。後者は実際のNEW-ENVIRON byteまで4組を比較するが、空HPT/Unicode機種/未知CCSIDは追加候補。
- `session/aid-keys.ts:4,23,35,39,47`: 34個の直接code（F24+Enter/Page2/Clear/Help/Print/RecordBackspace/PA3）とheader専用SysReq/Attn/TestRequest。F1–12=31–3C、F13–24=B1–BC。reverseも直接codeだけ。型は37キーだがaidCodeOfは特殊3キー全てNone（関数コメントはTestRequest記載漏れ）。PageUpはRollDownの0xF4、PageDownはRollUpの0xF5。
- 特殊TestRequestは `session/session.ts:740` でTRQへ。欄無し送信policyはcode変換とは別（`test/no-data-aid-home.test.ts:44`）。未知キー反射を避ける責務もsession側（`test/aid-key-no-reflection.test.ts:65`）。直接全34往復・全256逆引きが保存契約候補。

## Byte/GDS/定数:小さい関数にも原子的でない境界

- `packages/tn5250/src/protocol/bytes.ts:4`: readerは元Uint8Array参照保持、bytes/peekUpToはsubarray view（copyではない）。peek/peekAtは非進行、u8は成功時のみ進むがu16は2回u8なので残1byte失敗時に1byte消費する。bytes不足時は進まずPROTOCOL_ERROR、文字列はneed/haveを含む。skipはbytesと同じ。peekUpToは不足時も例外にせずshort view。
- 負/小数n/aheadは明示検証なしでJS index/subarray/算術が働く。Rust usizeの通常域と同じ契約に無言で丸めない。reader offset・失敗後残量・view alias、writerの最終owned copyを分けて採る。
- writer (`bytes.ts:66`) はu8/配列全要素を &FF、u16はJS signed bitwise後上位/下位を &FF。NaN/Inf/小数/大数はJS ToInt32の観測域。toUint8ArrayはLL patchをしない（コメント`:88`からそう読まない）。
- GDS parse (`gds.ts:24`) は最初LL=actualを検査→type12A0→reserved2読み飛ばし→varHdrLen>=4→flag1/flag2/opcode→拡張部skip。flag2/reserved/未知flag1は保持せず、opcodeは任意byte。返すdataは元recordのview。短いheaderはreader固有文言、LL不一致がtype等より先の優先順位になる。
- build (`gds.ts:73`) は10+data.lengthをu16へ巻き、拡張header無し、flag1はstrict trueだけ、flag2既定0。最大data65525を超えても元は生成し、parseするとLL不一致になる。安全Rust上限を設計で決める必要がある。
- CLIENT_FLAG2=80 (`:66`) は汎用builderの既定ではない。negative (`:95`) はopcode0/ERR/flag2=0/sense4byteBE。普通read応答は `protocol/read-response.ts:426,626` で80を明示、SysReq/Attn等flag recordは同`:638` に0を残す判断がある。元gds冒頭の「全レコード80」というコメントと実呼出差をACS確認事項としてrootへ送る。
- `protocol/constants.ts:7,10,25,34,91,153,160,168,173,212,217`: GDS/type/opcodes/headerbits/ESCcommands/orders/UNMAPPABLE/controldata/AID/attribute/FFWが全export。constantsは実装済機能一覧ではない。UNKNOWN1C/1Eは文字置換、1Fはunmappable、SO/SI/NULはcontrolData集合外。controlDataTextは入力検証せず07→DEL/他すべてspace、isAttribute/isControlDataは数値区間比較なのでJSでは区間内小数もtrue。

既存 `test/gds.test.ts:28,46` はread/write成功、u8EOF、roundtrip、LL不一致、既存trace読解が中心。type誤り/全truncation/varHdrLen3,4,255/拡張/flag2無視/全flag/65525境界/失敗offset/view共有は追加pure契約が必要。否定応答の順序とbyteは `test/negative-response-order.test.ts` のsession試験にあるが、本workで画面処理全体まで移植したと扱わない。

## research/designへ渡す未確定事項

1. raw UTF-16 device文字列/Unicode uppercaseの正確範囲、env共有とRustsnapshot、random注入/例外の所有境界。
2. NVT有効寸法・signed cursor・checked生成量、GDS最大length・reader失敗後offset/view共有を保存するかowned APIにするか。
3. JS宣言外numeric/undefined/prototype等を通常typed Rust契約へ混ぜない分類と、意図する拒否の別目標。
4. CLIENT_FLAG2の原版呼出例外、I906の装置名扱い、複数`=`桁/周回、NVT screen-end適用結果をrootのACS/実測で確定すること。ここでは未確認。
