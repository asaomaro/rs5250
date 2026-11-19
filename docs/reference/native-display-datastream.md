# Native 5250 display datastream

`ts5250_tn5250::datastream` は、完全なGDS recordをprivate表示状態へ適用するpure Rust層です。接続、認証、ソケット、時計、環境設定、GUI、Node.jsを必要としません。旧Node API・保存形式・Java objectのreaderは持ちません。

## 公開入口と単位

- `DisplayState::new(DisplayConfig { ccsid, alternate }, DisplayLimits)` はnormal 24×80から開始します。alternateは `ScreenSize::Size24x80` または `Size27x132`、確認済みCCSIDは37/273/930/939/1399です
- `apply_record(&[u8]) -> Result<Applied, DisplayError>` はGDS headerを含む1 recordを受け取ります。TelnetのIAC/EOR処理はwire層の責務です
- `acknowledge_message()` はmessage復元と保留record再開を同じtransactionで行います。自動ackや再試行はしません
- `screen(&ScreenLimits)` はcallerとownerの各上限の小さい方で、状態を進めずimmutableな `Screen` を返します
- `input_status()` はcursor/locked/insert/awaiting_help/sysreqの固定metadataを無割当で返します。`input(InputAction)` による論理編集/AIDと完全READ・Sysreqの契約は[入力層](native-display-input.md)を参照してください
- `Applied` は `screen`、owned `effects`、`Progress::{Complete, AwaitingMessageAck, AwaitingSystemRequestResponse}` と同時点の `InputStatus` を持ちます。通常の失敗は試行前の状態を保持します。正常なsuspendは有効prefixをcommitします

座標・宣言len・`input_len` は0起点の物理桁です。文字列はRust `String`、公開Glyphはscalarと `Columns::{One, Two, Four}` です。UTF8 byte位置や一般Unicode幅と混同しません。privateには現在の翻訳値、真正なwire u16、DBCS/NLS role、dirty区間を別に保持します。部分上書きで破断したspanは、独立した表示値を消さずOneへ分けます。

FieldSpecの宣言 `len` は秘匿範囲、`input_len` は現在の入力参照範囲です。Unicode欄の入力範囲は現在の翻訳値から導きます。`max_return_bytes` はUnicode READの要求byte数で、既定は宣言byte長/2 unit、指定時は指定byte長/2 unitをprivate physical owner内から返します。宣言末尾より先も読み、実owner外やScalarの片割れはReplyCapacityです。non-Unicode READは宣言Host長を使い、この値を無視します。

## 対応範囲

標準WTD、SOH/RA/EA/TD/SBA/WEA/IC/MC/SF、確認済みDBCS field controls、CCSID-based WDSF Unicode、WCC、CU/CUALT/CF、ROLL、WECとack/continuation、native自己保存/復元を実装しています。未対応order・FCW・GUI/ENPTUI・HTML DDS・startup用misc/header等は固定の型付き拒否とし、未知入力を空画面や成功へ置換しません。opcode0では表示commandを実行せず、startup交渉自体は後続Sessionの責務です。

field READ-all/modifiedと6種類のscreen READはlogical GDSを生成し、GDS6/7とinline72/83およびscreen READ命令時点の完全返信を返します。neutral gridのみが対象で、6Cの最終行は全幅本文とtrim由来header長を保持します。非最終行のNLS tailは実測された情報破棄を避けて保持します（native-display-input F41–43/D18）。GDS8/13–17は本文がある場合に同じ命令parserを使いincoming opcodeを返信へ保ちます。空本文ではcommand contextと保留AIDを変更せずfooterも実行しません。保留AIDは命令完了後・WCC2適用前のcursorで一度だけ返信し、その後WCC2を進めます（F44/D19）。公開入力は同じfield返信ownerを呼び、READ無しの通常AIDはlockして保留します。Attn/TestRequest/error-helpは個別のheaderで返します。`QueryRequest(QueryKind)`はcapability要求であり、その完全返信やprinter/session統合は後続です。`SendRecord(Bytes)`は実際に生成したGDSを所有し、debug表示は本文を含みません。ErrorMessageとMessageWaitingは別の状態です。

SBCS/UnicodeとOnly/Pure/Either/Openの上書き・挿入・Delete/Backspace・eraseはprivateな値操作kernelにあります。全glyphとUTF16を保持してからcommitし、Unicode入力は移動された意味のあるprefixも返却容量へ数えます。NLSはglyphではなく物理位置の書式として保ちます。Eitherの型変更も拒否時にはcursor・値・MDTを保持します。Unicode併用のOnly/active Eitherは実在する先頭SOと対応SIの内側だけを編集し、SIを動かさず範囲不足を拒否します。Pureは宣言範囲・返却容量内で完全なpairを増やせます。通常OnlyではホストがSO/SIを通常値へ上書きした欄もDelete/eraseで編集でき、末尾の予約slotを保ちます。DBCS mode指定が無くても、実受信shift roleを持つinline SO/SIのnarrow入力とEOF閉鎖を処理します。Unicode fallbackのbyte値だけをSO/SIとして扱いません。通常Only/active EitherのField/Input消去は先頭の予約slotも保ちます。短いrunの片側区切りだけを残す消去や、破断pair・不完全な構造は成功扱いしません。公開input dispatcherはこれらのkernelと欄移動・mandatory完了を同一transactionで呼びます（native-display-input D25–D35）。

`ContinuationFailed` は再開呼出し直前へrollbackした上で返すfatal dispositionです。callerはその状態を破棄してSessionを閉じます。Busy/NotAwaitingMessageとは区別します。

## 入力結果とkeyboard状態

`Accepted`は操作の完了、`Ignored`はkeyboard lock・Help待ち・host error表示による抑止、`Rejected`はoperator検査または符号化/返却容量の拒否です。operator拒否は固定番号を含むHelp要求を返し、HostError抑止と符号化/容量拒否はAlarmを返します。入力値や返信本文はDebugやエラーへ含めません。

文字を受理した後で自動欄移動やAID検査に失敗した場合は、受理済み文字とMDTを保持したまま`Rejected`になり得ます。資源・返信生成・投影等の`Err`は操作全体をrollbackします。通常message待ちの継続recordに対する入力はBusyです。Sysreq待機WTDだけは `AwaitingSystemRequestResponse` として入力を同じ累積Ledgerで受け、Sysreq解除後に同trialで再開します。過去のprefix返信や既読WCCを再実行しません（入力work D46）。

Reset・方向キーによるHelp解除は保存messageのsubset復元を使います。通常Resetはinsertを解除しますが、cursorやmaster MDTを初期化しません。Sysreqのlock gateで抑止されるResetは復帰せず、復帰する場合もsnapshotのinsert/lockが戻るため最終trueがあり得ます。WECのHelp用4byteはmessageとは別のprivate ownerで、IC/属性を除いたその命令のpayloadだけを読み、不足分をゼロで補います。公開応答・Debug・native saveへ保存しません。SOH-PFはglobal mandatory entryのoperator7だけを免除し、先行cursor移動を保持します。位置0の違反は有効な位置として扱います。AID送信時のerror32はsigned/right-zero/right-blank未完了だけで、明示Field Exit指定だけの欄は拒否しません（F95–F101、D42–D45）。

この入力層はソケット送信やhost受理、OSのIME・clipboard、UIのキー割当を検証したものではありません。Sysreq snapshot/待機/復帰と入力用PS表・返信用DS表の所有は[入力層のSysreq契約](native-display-input.md#sysreqと継続)を使います。READはresolved host表と現在physical、native保存の欄はcurrent入力表を使い、無条件の表同期をしません。

## 保存とgeometry

native v2はmagic/version/長さとCCSIDを検査する独自のbounded binaryです。 current-onlyでversion2だけを受理します。headerのmaster bitとfield runtime exit-readyを保持し、masterはcurrent OR saved OR通常startの復元modified欄でmergeします。旧形式のfallback、inflate、自動移行、外部実行はありません。全体を借用preflightしてから配列を確保します。保存時はmessageを解除し、snapshotのactual dirtyだけ解決します。現在のlive ownerをsnapshot作成のために変更しません。

保存するのはphysical領域、global field table/navigation、選択されたcursor/home/insert/lock/read/AID/SOH/IC等です。MC、即時READ latch、msg light、外部NLS runtime、continuationを丸ごと保存しません。partialのglobal field復元は物理領域外にも及び、Only/Pure初期化、raw hostと独立したdelimiter/MDT、返却長を考慮した終端を再構築します。

partialの各row-strided chunkはflat plane内を検査します。col+widthが行を跨ぐだけでは拒否しません。個別guard外のfull fallbackでもpartial response framingを保持します。full復元SBAは0、partialは最後のchunk末尾で、plane末尾は0です。

geometry縮小後の訪問済みtailはprivate inactive sliceへ保持します。CUは選択したactive領域だけを消去し、dirtyはinactiveへ残り得ます。公開Screenはactiveだけを扱い、retained/working/scratchは実inactive長も計上します。未訪問tailは初期Nullです。Sysreq復帰後にactive外のglobal欄metadataをprivate実physical boundへ保持する場合も、公開metadataは宣言全域がactive内の欄だけです。native v2は復元先の実physicalを根拠にglobal metadataを検査し、未訪問tailを要求する復元を拒否します。異なるterminal configuration間で任意に運べるportable snapshotとはしません。

ACSの正常な自己復元で末尾Four/Unicode unitやrow1defaultの非表示情報が失われる事実をrootが二JVMで確認しました。nativeはこの限定情報破棄を模倣しません。全内部planeやsourceのobject形式との同一性を主張するものではありません。根拠はwork `20261115-native-display-datastream` のF57/D32、F58–F61/D33–D35です。

## 上限

| 資源 | 既定 |
|---|---:|
| input bytes/record | 65535 |
| commands/orders | 4096 |
| field controls/SF | 128 |
| effects | 4096 |
| native saved payload bytes | 60000 |
| complete reply bytes（header込み） | 65535 |
| retained bytes | 2 MiB |
| working bytes | 64 MiB |
| Screen cells/fields | 16384 / 1024 |
| Screen raw bytes/text bytes/query bytes/matches | 65536 / 65536 / 16384 / 16384 |
| shared Work | 8388608 |

新規field tableはさらに600欄を上限とします。0も有効で、既定値へ置換しません。retained/workingはRSSではなく論理owned量です。Workingはdropで返さず、継続recordのinput/commands/effects/Workと同様にackやSysreq待機中の入力を跨いで累積します。64 MiBは罫線付き27×132/130文字の継続操作に合わせた論理累積上限であり、RSS64 MiBの保証ではありません（入力work D50と罫線保存work D6）。各projectionの出力個数上限だけはその出力ごとに検査します。

## RAM-only display_probe

検証専用exampleは、stdin/stdoutだけを使います。実recordやlive digestをファイル・ログへ保存せず、比較はRAM内で完結させます。digestも画面由来データとして扱い、公開receiptへ残しません。

```sh
cargo build -p ts5250-tn5250 --examples --offline --locked
cargo test -p ts5250-tn5250 --all-targets --offline --locked
cargo clippy -p ts5250-tn5250 --all-targets --offline --locked -- -D warnings
```

Windowsではnative Windows Rust環境から同じCargoコマンドを実行します。Linux executableをWindows検証へ流用しません。通常試験はNode/ACS/元repositoryを起動せず、保存済み数値とnative直接期待値を使います。ACS/実機比較はroot所有の別検証です。

入力schemaは次です。未知property、重複key（nestedも含む）、型違い、小数・負数・負のzero、範囲外を拒否します。stdin最大1MiB、steps最大4096、各record最大65535byteです。追加CLI引数、パス、host、資格情報、ラベルを受け付けません。

```json
{"version":1,"ccsid":37,"alternate":2,"steps":[{"record":[0,15,18,160,0,0,4,0,0,2,4,17,0,0,193]}]}
```

`alternate` は2または5、operationは `record:[u8...]`、`ack:true`、`input:{...}` のいずれか一つだけです。typed character/key/AID/move_toの厳密JSONは[入力probe手順](native-display-input.md#厳密なjson入力)を参照してください。opcode0はSession向けstartupとして明示routeし、display適用成功に数えません。GDS自体が不正ならstartup-shaped inputでも拒否します。

出力は `{"version":1,"ok":true,"results":[...]}` です。`ok:true` はschema処理成功を表し、全record適用や比較合格を意味しません。各結果は以下です。

- `status:"applied"`: index/progress、rows/cols/field_count/masked_cells、one_columns_only、nonblank_unmasked_cells、text_digest、effectsの件数/Send合計長/返信digest、5項目input_status。input stepには固定分類のinput_outcomeも付きます
- `status:"startup"`: index/routeのみ。digestは出しません
- `status:"error"`: indexと固定error分類。`status:"fatal"` の後はcaller側を閉じ、残stepは `status:"closed"` です

出力全体は最大8MiBで、serialize前にも残量を検査します。schema検査・処理・出力上限の失敗ではstdoutを書かず、固定stderr・非zero終了とします。最終stdout書込が途中で失敗すると部分出力が残り得るため、受信側は終了成功と完全なJSONの両方を確認します。画面本文、raw、送信payload、field値、入力値、動的診断を印字しません。

### Digest v1

SHA256へ以下を順に渡し、小文字hex64桁だけを返します。

1. ASCII domain `ts5250-display-public-v1` と終端NUL
2. rows、colsを各u16 big-endian
3. 全physical cellを順に1個ずつu32 big-endian

public Blank/hiddenをmaskし、bypassを含む**全field宣言範囲**をmaskします。maskがTwo/Fourの一部へ掛かれば全spanへ閉じます。masked cellはU+0020、未masked Glyphはそのscalar、Trail/Null/Attribute/ShiftはU+0020です。Control07はDEL、1Cは `*`、1Eは `;`、他ControlはU+0020です。色、FFW、raw、field metadata自体はdigestへ入れません。active Sysreq中は開始前に受け取った最大1024件のpublic宣言もgeometryへclipしてunionし、全spanをマスクします。CF後もactive Sysreq中は観測用宣言を保持し、mode終了後に破棄します。private/inactive欄の完全inventoryを公開したとは意味しません。reply_digestsは別domainで完全logical GDSをhashし、liveでは両digestをRAMだけに保持します。

`one_columns_only` はpublic snapshotにTwo/Four/Trailが無いことです。hiddenは既にBlankなのでprivate幅の証明ではありません。live SBCS/One比較ではACS側でも対象範囲を別途確認します。`nonblank_unmasked_cells` は最終scalar列の非U+0020数で、初期空画面だけの一致を実表示証拠へ読み替えません。geometry/field_countとdigestの適用範囲を合わせて比較します。

## 後続

利用者AIDの公開入力・標準欄編集・自己検算/mandatory完了と完全READは[入力層](native-display-input.md)にあります。Session/transport、startup/capability交渉、trace、PrinterSession、新端末UI/IME、未対応FCW/GUI/ENPTUI、実ホストがnative保存積荷をechoする操作は後続です。各workの両OS・compiled・既存native GUI・live RAM検証の合格範囲は正式検証記録で確定します。

共有SBCS scalarの補正により、CCSID930/939のE1はEuroとして表示します。実ACS HODはこの2例を空白へ置換しますが、hostserver converterではEuroが往復します。情報破棄を模倣しない規約に従う限定例外です。元のACS全byte数値は保存し、回帰で元の空白観測とnativeのEuroの双方を検査します。根拠はwork `20261116-native-hostserver-program/01-pure-program` D5と`verification/t6-hod-scalar-source.json`です。全DBCSや全端末設定の一致を示すものではありません。
