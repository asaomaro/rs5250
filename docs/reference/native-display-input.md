# Native欄入力とREAD応答

`ts5250_tn5250::datastream` は、受信表示と同じprivate状態へ論理入力を適用し、READやAIDの完全なlogical GDS返信を生成するpure Rust層です。ソケット・時計・GUI・Node.jsを必要としません。旧Node/TS API、保存形式、初回移行、キー番号の互換受付は持ちません。[表示適用](native-display-datastream.md)、[公開画面モデル](native-screen-model.md)、[wire層](tn5250-wire-compatibility.md)と合わせて使います。

## 公開入口

型は `datastream::input::{InputAction, InputKey, InputOutcome, InputBlock, InputRejection, InputApplied, InputStatus}` と `aid_keys::AidKey` から直接参照します。

```rust
pub fn input(&mut self, action: InputAction) -> Result<InputApplied, DisplayError>;
pub fn input_status(&self) -> InputStatus;
```

上記は `DisplayState` のmethodです。`InputAction` は次の4形です。

| action | 単位・責務 |
|---|---|
| `Character(char)` | 1 Unicode scalar。文字列貼付け・grapheme分割・type-ahead queueではない |
| `Key(InputKey)` | 論理操作。OS/Java/browserの数値keycodeを受けない |
| `Aid(AidKey)` | 既存37種のtyped AID。header専用のSysReq/Attn/TestRequestも含む |
| `MoveTo { row, column }` | 0起点の物理座標。現在のactive geometry内だけを受理 |

対応 `InputKey` は `Left/Right/Up/Down/Tab/BackTab/Home/End/Newline/ToggleInsert/Backspace/Delete/EraseEof/EraseInput/EraseField/FieldExit/FieldPlus/FieldMinus/Dup/FieldMark/Reset` の21種です。欄の現在入力範囲、mandatory-entry/fill、right-adjust、Mod10/11、signed数値、Dup/FieldMark、auto-enter、FFW/物理MDT/独立masterを共通ownerで扱います。

CCSIDは37/273/930/939/1399、geometryは通常24×80と構成上のalternate24×80/27×132です。SBCS/UnicodeとOnly/Pure/Either/Openの非continued標準欄を対象にします。補助scalarの入力占有Twoと、受信した真正UTF16 unitからのFourを区別し、glyph全体と各planeを保って編集します。Unicode欄の返信はUTF16BEであり、FCWのCCSID値を汎用文字codecへそのまま渡しません。plain入力はsession codecで真正に表せるものだけを使います。

continued/wordwrap/resequence、Bidi/hex/word単位編集、非zero grid、ENPTUI/GUI/HTML DDS等は明示Unsupportedです。静的checkerやmetadataの保持を、これらの実操作対応と読み替えません。

## 結果と状態

`InputApplied` は `applied: Applied` と `outcome: InputOutcome` を持ちます。`Applied` はowned Screen/effects/progressと同時点のstatusを一組だけ返します。`InputStatus` は `cursor: usize` と `locked/insert/awaiting_help/sysreq: bool` の5項目で、`input_status()` は無割当で現在値を返します。

| outcome | 意味 |
|---|---|
| `Accepted` | 操作を完了。AIDは返信の生成またはREAD待ちへの保留を含む |
| `Ignored(Locked/AwaitingHelp/HostError)` | keyboard lock・Help待ち・host error表示による抑止。文字受理として数えない。HostErrorはAlarmも返す |
| `Rejected(Operator(code))` | operator検査の拒否。規定のcursor/help状態とerror-help要求を返す |
| `Rejected(Encoding/ReturnCapacity)` | 候補文字の符号化または返却容量を満たせないlocal拒否。番号を創作せずAlarmを返す |
| `Err(DisplayError)` | 資源・不正・未対応・投影/返信生成等の失敗。call直前の私有状態とauxを保持する |

入力全消去は、active画面外へ保持されたものも含む全global modified nonbypass欄を実physical owner上で処理します。全欄の消去計画・whole-glyph境界・費用を検査してからまとめて適用し、Only/activeEitherの予約slotとNLSを保持します。カーソルや通常の欄移動の参照範囲はactive画面のままです（当work D54/F112）。

`Rejected` は最終suboperationの拒否です。文字の受理後に自動欄移動や完了検査が失敗した場合、受理済み文字とMDTを保持したままcursor/errorだけが変わるため、callerは必ず `InputApplied.applied` を使います。`Err` のtransaction全rollbackと混同しません。入力char、private Host/Text、返信本文を自動Debugやエラーへ含めません。

通常AIDはREAD無しなら保留してlockし、READ有りならそのkindの返信を生成します。SOH-PFはglobal mandatory entryのoperator7だけを免除し、先行helperのcursor移動とcurrent欄検査を残します。位置0の違反も有効です。WECのHelp用4byteはmessage保存とは別に保持し、現在命令のIC/属性を除いたpayloadだけを読み、不足をゼロで補います。後続commandを盲読しません。

## 完全READ返信

`Effect::SendRecord(Bytes)` はheader/LL/bodyを含む完全なlogical GDSです。`ReadRequest`を返して本文生成をcallerへ残す入口はありません。IAC二重化とEORは[Telnet owner](tn5250-wire-compatibility.md)が一度だけ付けます。`QueryRequest`はcapability要求のままで、完全capability返信は後続Sessionの責務です。

| family | 選択・本文 |
|---|---|
| 欄all 06/42/72 | masterと対応する欄列挙に従いSBA無しで連結。Nullはspace。signed plainのsign除去/負overpunchを区別 |
| 変更欄 07/09/52/82/83 | modified欄を対応する順序でSBA付き返信。末尾Nullを除去。09/52の内部Null・sign規則は他kindと別 |
| 即時72/83・GDS6/7 | 命令地点の状態からAID0で生成。後続WTD後の最終Screenから逆算しない |
| screen62/66 | active HostPlaneのplain返信 |
| screen64/68 | 行trim/NLS命令/byteとlogical row FFを生成 |
| screen6A/6C | 受理済みneutral gridだけ。6Cの最終行full-width/trim由来lengthとNLS情報保持差を区別 |

06/07/09はGDS由来のREAD種別、42/52/82/72/83等は表示命令との区別が必要です。GDS8/13–17も受理する本文を同じparserへ通し、incoming opcodeを返信へ保ちます。queued AIDは該当footerで一度だけ生成し、WCC2後の状態へ取り違えません。通常AID・screen READ・special headerの違いと数値目標は当workのresearch F22/F24/F40–44/F95以降に記録しています。

READの欄列挙と入力欄navigationは別です。bypassを一律除外せず、READはresolved host formatと現在のphysical値を使います。Unicodeは意味scalarと真正WireUnitを区別し、Trailを重複emitせず、incoming FFFF fillerを除きます。既定要求は宣言byte長/2 unit、`max_return_bytes`指定時はそのbyte長/2 unitです。要求を満たすまで実physical owner内を読み、宣言末尾より先も対象になり得ます。実owner外や1 Scalarの片割れになる要求は `ReplyCapacity` とし、値を黙って切り捨てません。non-Unicode READは宣言Host長を使い、このmaxReturnを無視します。

返信は同じcount/emit規則で予算検査後に確保します。hostへの実送信・送信失敗後のclose・受理確認はSession/wire callerの責務です。返信生成の合格はサインオンやhost操作の合格ではありません。

## Sysreqと継続

Sysreqは通常のWEC messageとは別のsnapshotを一つだけ所有し、一時入力欄を作ります。再SysReqは二つ目を作りません。Enterは送信時点のcurrent入力表の先頭欄からraw Hostを取り、末尾Nullだけ除去・内部Nullをspaceにしてspecial返信を生成し、選択されたsnapshot subsetへ戻します。通常のfield READ formatterやUnicode再符号化へ置き換えません。gateを通ったResetは返信せず復帰します。CF後などlock gateでIgnoredになるResetは復帰しません。復帰したsnapshotのinsert/lockが最終状態へ戻るため、Reset後もtrueになる場合があります。他Aidやoperator拒否時のerror/helper規則も同じdispatcherで扱います。

- 通常message待ちでは `Progress::AwaitingMessageAck` と固定Busyを維持します
- Sysreq中のWTDだけは `Progress::AwaitingSystemRequestResponse` で有効prefixを返し、Sysreqへの入力を同じ累積Ledgerで受けます。解除後に同じtrialで保留WTDを再開します
- Arc/tape offset/既読WCC/partialを保ち、入力byteを旧tapeへ連結しません。header・課金・返却済みprefix effectsを再実行しません
- 再開試行の失敗は直前状態へrollbackして `ContinuationFailed` を返します。callerはそのstateを破棄しSessionを閉じます。通常Busy等のpreflight拒否とは別です

入力用PS表とホスト用DS表は、current/snapshot/必要時Detachedの実ownerを区別します。欄編集・公開投影・native保存の欄表はcurrent入力表、field READの欄選択はresolved host表、本文は現在physicalです。CF/SOH/NetRestore/Reset等の後に無条件同期する設計ではありません。

復帰はcurrent geometryを維持し、snapshotの実physical prefixと、その外の現在visited tailを保ちます。normal snapshotからalternate currentへの通常復帰はSource例外対応として `InvalidAddress`/atomic rollbackです。CU/CUALTだけは先にSysreqを戻し指定geometryをclearする限定回復を持ちます。active外のglobal欄metadataは実physical boundでprivateに保持し、公開metadataは全宣言がactive内にある欄だけです。

current入力表・snapshot・Detachedに実在するnonDisplay宣言をactiveへclipしてunionし、whole-glyphへ閉じてすべての公開Screenへ適用します。CFで廃止した宣言を永久保持するtaint履歴は作りません。これは製品の秘匿規則で、後述probeの全宣言マスクとは別です。WCC1の欄MDTリセット/消去もglobal欄の実physical ownerを使い、active配列へ切り詰めません。所有・復帰・情報保持差は当workD46–D51が現行契約です。

FCW `0x86` の継続欄は、同じ入力APIで区間の移動と編集ができます。ホスト指定の語送り、Unicodeの継続欄、保存後の入力と返信は[TN5250継続欄の入出力](native-tn5250-continued-fields.md)を参照してください。

## 保存と費用

native保存はcurrent-only v2で、旧version reader、互換adapter、自動rewrite、初回移行を持ちません。保存する欄はcurrent入力表で、Sysreq modeやHostFormatの参照状態そのものを保存しません。masterはcurrent OR saved OR通常startの復元modified欄でmergeし、start0の利用者変更は保存masterで保持します。復元先の実physicalに依存するmetadataもあるため、self-saveを任意のfresh stateへ運べるportable形式と呼びません。未訪問tailを要求する復元は拒否します。

`DisplayLimits.max_working_bytes` の既定は**64 MiB**です。27×132の罫線付きの通常130文字上書き・Enter・待機WTD再開を、同じ累積Ledgerで完了できるようにした上限です（入力work D50と罫線保存work D6）。drop後も同じ処理区間のWorkingを返さず、明示0/小上限も有効です。RSSや最大同時常駐量が64 MiBという意味ではなく、任意回数の操作成功も保証しません。Retained既定2 MiB、shared Work既定8,388,608、完全reply既定65,535byte（header込み）は別資源です。

## 検証用display_probe

exampleは製品APIやsocket clientではありません。schema全体を先に検査してから処理し、通常試験にNode/ACS/Java/元repoを要求しません。repo rootから先にexamplesをbuildします。

```sh
cargo build -p ts5250-tn5250 --examples --offline --locked
cargo test -p ts5250-tn5250 --all-targets --offline --locked
cargo clippy -p ts5250-tn5250 --all-targets --offline --locked -- -D warnings
```

以下は独立した合成CU/WTD・通常4桁欄・READ42を使う入力例です。実環境のrecord・入力・返信・digestをファイルへ置く例ではありません。

```sh
env PATH=/no-node-runtime ./target/debug/examples/display_probe <<'JSON'
{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[0,32,18,160,0,0,4,0,0,2,4,64,4,17,0,8,17,1,2,29,64,0,32,0,4,19,1,3,4,66,0,0]},{"input":{"character":"X"}},{"input":{"aid":"enter"}}]}
JSON
```

WindowsはWindows用MSVC exampleを同じtarget-dirにbuildし、PowerShell等からその `.exe` を使います。Node無しPATHの設定と実行後の復元を行い、Linux executableで代用しません。上の合成例の結果と最終両OS・live検証の判定はrootが正式記録で確認します。

### 厳密なJSON入力

root objectは `version:1`、`ccsid:37|273|930|939|1399`、`alternate:2|5`、`steps` の4項目です。stdinは最大1 MiB、stepsは最大4096、各recordは最大65535byteです。追加CLI引数、path/host/資格情報/label/limitsは受け付けません。

各stepは `record:[u8...]`、`ack:true`、`input:{...}` のどれか一つだけです。inputも次のうち一つだけを持ちます。

| input property | JSON値 |
|---|---|
| `character` | 正確に1 scalarの文字列。空・複数scalar・`e`＋combining mark等は拒否 |
| `key` | 下記21名のexact snake_case文字列 |
| `aid` | 下記37名のexact snake_case文字列 |
| `move_to` | `{"row":integer,"column":integer}`。shape上限row0..26/column0..131。現在active geometry外はlibraryのErr結果 |

key名は `left/right/up/down/tab/back_tab/home/end/newline/toggle_insert/backspace/delete/erase_eof/erase_input/erase_field/field_exit/field_plus/field_minus/dup/field_mark/reset` です。

AID名は `enter`、`f1`–`f24`、`page_up/page_down/clear/help/print/record_backspace/pa1/pa2/pa3/sysreq/attn/test_request` です。大文字別名、Java keycode、略称aliasは受けません。未知property、nestedも含む重複key、mixed operation、型違い、小数/負数/負のzero、範囲外、後続garbageを拒否し、後半stepがschema不正でも先行stepを実行しません。one-scalarをschemaが受けたことは、その文字を欄規則が受理する意味ではありません。

### 結果と二つのdigest

出力は `{"version":1,"ok":true,"results":[...]}` です。`ok:true` はschema処理成功で、全操作受理や比較合格ではありません。

- `status:"applied"` はScreenの安全metadata/digest、progress、effects、5項目の `input_status` を返します。input stepでは `input_outcome.kind` が `accepted/ignored/rejected` となり、必要な固定reason/operator番号だけを付けます
- ignoredのreasonは `locked/awaiting_help/host_error`、rejectedは `operator/encoding/return_capacity` です。operatorだけが固定byte番号を `operator` propertyへ持ちます
- progressは `complete/awaiting_message_ack/awaiting_system_request_response` です
- `status:"startup"` は正常GDS opcode0の明示routeで、表示適用件数やdigestへ含めません。不正GDSをstartupとして黙認しません
- library拒否は `status:"error"` と固定分類です。fatal continuationは `status:"fatal"`、以後は `status:"closed"` です

`effects` は件数/Send合計長と `reply_digests` だけを返し、reply本文を印字しません。各digestはSHA256へ **`b"ts5250-display-reply-v1\0"`＋完全logical GDSの全byte** を渡したlowercase hex64桁です。LL/header/bodyを含み、Telnet IAC escape/EORを含みません。SendRecordの順序と重複を保持し、READ以外のspecial/error/save返信も同じ規則です。

画面 `text_digest` は[表示probeのdomainとphysical scalar規則](native-display-datastream.md#digest-v1)を使い、current公開Screenの全field宣言（bypassを含む）とhiddenをマスクします。active Sysreqの間は、開始前に受け取った最大1024件のpublic欄宣言も保持してunionし、現在geometryへclipしてTwo/Four全spanへ閉じます。CF後もSysreq中はこの観測側宣言を保持し、modeが終われば即破棄します。これはprivate/inactive欄の完全inventoryを証明するものではなく、製品のnonDisplay規則やCF後の欄寿命とも区別します。

出力全体は最大8 MiBです。schema/処理/出力上限失敗ではstdoutを書かず、固定stderr・非zero終了にします。最終stdout書込が途中で失敗すると部分出力が残り得るため、receiverは終了成功と完全なJSONの両方を確認します。実画面・実入力・reply bytes・画面/返信digestはRAM内で扱い、永続receiptへ残すのは安全metadataと一致boolだけです。

## 根拠と後続

原典/複数観測・具体的な情報保持差と訂正は[当workのresearch](../../.aidev/works/20261115-native-display-input/research.md)と[decisions](../../.aidev/works/20261115-native-display-input/decisions.md)を参照してください。Source例外・Unicode破損・内部API合成をnativeの通常一致やhost受理の証拠にしません。通常fixtureは合成数値だけです。

本書はpure実装の入口と再現手順です。T10の最終Linux/Windows/compiled/live/native回帰と正式test/reviewは、当workの検証記録で判定します。実Session/transport/TLS/認証、完全capability返信、trace/PrinterSession、新端末UI/OSキー割当/IME/clipboard/実印刷、未対応拡張とnative保存の実host echoは後続です。全移行完了・サインオン・host受理・実UIの合格へ広げません。
