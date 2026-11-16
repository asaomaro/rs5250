# 仕様: native欄入力とREAD応答

## 概要
既存DisplayStateの未秘匿Frameを唯一の編集/返信ownerとし、typedな一操作入力と、要求命令時点の完全GDS返信を追加する。公開Screenは現在と同じ秘匿済みimmutable projectionである。全入力/受信/ackが一つのtrial/累積Ledgerで検査・効果生成・投影した後にcommitする。旧Nodeの公開型・設定・初回移行・Javaのキー番号/保存objectは製品契約にしない（D6–D9）。

## 設計方針
返信を最後のScreenから作る案は、秘匿と時点を失うので採用しない。入力規則をGUI/Sessionへ複製しない。文字ごと/論理キーごとのtyped actionは1call=1transactionとし、文字列貼付けやtype-aheadの一括処理は後続Session/UIがこの入口を使って設計する。入力値を自動Debugへ含めない。

ACSに合わせる正常目標と、測定済み情報破棄を避ける意図した差を別々に試験する。D7の差は包括的な「ACSより厳格」ではなく、F17/23/26–32ごとの具体規則である。各taskはnative試験と独立内部点検後local commitし、全workのtest/reviewを別途行う。

## 対象範囲
- `crates/tn5250/src/datastream/` のtyped入力、private編集/返信、Frame/controls、apply/ack、保存、Ledger/Effectsと試験
- `screen/` の既存文字種/width/checksum/navigation primitiveの必要な内部共有。公開static checkerと完全editorを同一と扱わない
- `protocol/gds.rs`/`telnet`/`model::Bytes` は既存ownerを利用し、同機能の返信framer/escapeを複製しない
- compiled `display_probe` の有界入力操作とRAM-only reply比較、合成fixture/試験、`docs/reference/native-display-input.md` と既存display手順の同期
- CCSID37/273/930/939/1399、24x80/27x132、通常/Only/Pure/Either/Open/Unicodeの非continued標準欄。FFWのshift/monocase/mandatory/adjust/selfcheck/auto-enter/explicit exit/dupを扱う
- READ0x06/07/09/42/52/72/82/83、screen0x62/64/66/68/6A/6C。grid派生は現在nativeが受理するneutral gridのみ。非zero gridは未実装として明記
- 既存37 AidKey、移動/Tab/BackTab/Home/End/Newline、Insert切替/Backspace/Delete/EraseEOF/EraseInput/EraseField、FieldExit/Plus/Minus、Dup/FieldMark/Reset
- continued/wordwrap/resequence拡張のeditor/READ、Bidi/hex/word単位編集/hostprint/ENPTUI/GUIは明示Unsupported。受信がmetadataだけ保持していたものでも、今回editor/READを成功stubにしない。親T10へ具体的な後続を残す
- socket/TLS/Session/PrinterSession/trace/新端末UI/OSキー割当/IME/clipboard/実印刷/既存利用者移行は今回対象外

## 依拠する既存の事実
- `internal-anchors.md` §1–6（source base9ba7c0c）、`datastream/mod.rs::DisplayState`/`apply.rs::apply_record/acknowledge_message/publish` がprivate Frame、message、pendingと累積Ledgerを持つ。`ReadRequest`は意図のみで本文は未生成
- `datastream/frame.rs::PhysicalCell/FrameField/Controls`、`field.rs::effective_input_len` はscalar/真正wireunit・DBCS/Unicode role・実inactive tail・FFW/宣言len/動的input_len/返却maxを区別する
- `screen/reference.rs` と `validation.rs` はreadonly navigation/静的検査。後者はfieldCCSID符号化も検査するため、F29のsource Unicode判定とは契約が違う。editor全体から丸ごと呼ぶ設計にはしない
- `protocol/gds.rs::build_record` は10byte header込み65535byte、`model::Bytes`はDebug長のみ、`telnet/engine.rs::send_record`がIAC/EORを一度生成する
- research F1–35と全`acs-*-observations.json`、live metadataが原典/複数経路の数値目標。source entry間はkeyProcessedを除いて比較する（F33）
- rootがdesign開始時に原典DS5250.processClearUnit:1435/processClearFMT:1494/processWriteErrorCode:1518–1558、PS5250.clearSysreqMode/clearErrorMode:877–899、Save5250Net.saveInformation/restoreNetNulls:85–189を追加直読した。CUはSysreq復元→error/help解除→master false→format消去、WECはSysreq復元→error設定→保存→help false。ネット保存の元subsetにmaster/fieldExited/errorHelpは無い。native追加masterはD9の明示例外である
- PS5250.convertSBCSCharToDBCS:4810はDBCS sessionのOnly/Pure/Either-activeで入力ASCII spaceをU+3000へ変える。rootは同methodとputSBChar/putDBChar:3334–3468を直読。一般Unicode normalizeで置換しない

## インターフェース / データ構造
### 公開入口
`datastream::input`を公開し、以下のnative型を持つ（Rustのvariant名はこの語彙を使用）。

```rust
pub enum InputAction {
    Character(char),
    Key(InputKey),
    Aid(AidKey),
    MoveTo { row: usize, column: usize },
}
pub enum InputOutcome {
    Accepted,
    Ignored(InputBlock),
    Rejected(InputRejection),
}
pub enum InputBlock { Locked, AwaitingHelp, HostError }
pub enum InputRejection { Operator(u8), Encoding, ReturnCapacity }
pub struct InputApplied { pub applied: Applied, pub outcome: InputOutcome }
pub struct InputStatus {
    pub cursor: usize,
    pub locked: bool,
    pub insert: bool,
    pub awaiting_help: bool,
    pub sysreq: bool,
}
// DisplayState methods:
pub fn input(&mut self, action: InputAction) -> Result<InputApplied, DisplayError>;
pub fn input_status(&self) -> InputStatus;
```

`Rejected`は最終suboperationの拒否を表す。文字受理後の自動欄移動がmandatory/modulusで拒否された場合は受理済み文字/MDTを保持し、InputApplied.appliedにcursor/error更新を含める（F76/D35）。資源・投影等のErrはtransaction全rollbackであり、このdomain拒否と混同しない。

MoveToはzero-based row/column、active geometry内のみ。ホストSBAのrow1col0特例を利用者のcursor APIへ持ち込まない。Cursorはflat zero-basedの非秘密位置。InputKeyは対象範囲の論理操作を列挙し、任意u32/Java番号を受け付けない。数値key対応はprobe内のsynthetic観測用だけである。

InputActionのDebugはCharacterの値を伏せ、MoveTo位置/論理キー名だけを許す。InputApplied/Applied/Statusは安全なDebugだけを持つ。入力値・Host/Text・返信bodyをDisplayErrorへ入れない。公開raw getter、mutable Screen、text setterを追加しない。

`Applied`へ`status: InputStatus`を追加し、受信/ack/Input後のScreenと同時点のcursor/keyboardを渡す。InputAppliedはAppliedを内包し、二つのScreenを作らない。現行ReadKind/Effect::ReadRequestは完全返信へ置換し、旧intent APIの互換入口は残さない。QueryRequestは今回のquery責務を変えない。

### 私有状態
Frame controlsへ`master_mdt`/`field_exited`/`error_help`/Sysreq関連の必要なruntime flag、FrameFieldへ`exit_ready: bool`を追加する。既存`aid`は`pending_aid`へrenameし、同義変数を増やさない。operator error codeはその操作のlocalな固定byteで、後から入力文字を推定するために保持しない。

Sysreqは`DisplayState`が`Option<SysreqSnapshot>`を一つ持つ。Snapshotはactive+実inactiveのPhysicalCell、global fieldsとnavigation、geometry、home/cursor/insert/lockの選択subsetを所有する。ネット保存やWECのSavedMessageとは異なるowner。二重Sysreqは二つ目を作らず、message/pendingとの重なりを黙ってoverwriteしない。受信/ack/inputすべてのtrial/retained/working計上へ結線する。

### 予算
DisplayLimitsへ`max_reply_bytes`（既定65535、header込み、hard上限も65535）/DisplayResource::ReplyBytesを追加する。0をdefaultへ読み替えない。D50により累積Working既定は32 MiB（27x132の正常130文字を同一pending予算で完走）。明示0/小上限とcounter非返却は維持する。既存InputBytesはCharacter UTF8 byte数、Commandsは1入力操作を消費する。キーの操作でもCommands=0ならclone前に拒否する。

Workは入力欄探索/幅判定/全てのcount/emit/シフト/検査/投影を累積する。Workingは元retained＋trial Frame/message/Sysreq clone＋EditPlan/codec結果/返信/header/effect置換/投影の同時所有をreserve前検査する。drop後も同一callの予約を返さない。Retainedはcommit後に残るFrame+message+pending tape/partial+Sysreq snapshotを一度ずつ数える。入力結果/effects/Screenはcaller所有として次callのretainedへ入れない。

## 振る舞いの詳細
### 一操作の試行
1. ~~全pending continuation中は固定Busy~~という一般化はF102/D46で撤回。通常messageは固定Busy、Sysreq待機WTDだけは既存累積Ledgerで入力し、解除後に同trialで続きを再開する。typed入力を旧tapeへ連結せず、header/WCC/既読command/effectを再処理しない
2. 入力長/操作数/位置を借用状態でpreflight。元retainedを計算し単一Ledgerを開始。private状態/必要auxをscratchへclone
3. lock→help→error gate。locked中はInsert切替/Sysreq/Attentionを許す。Resetはerror_mode時だけlock gateを通す。help中はReset/方向キーのみ解除して進み、それ以外はIgnored(AwaitingHelp)。通常locked拒否はIgnored(Locked)。error_mode中の文字/編集抑止はIgnored(HostError)+Alarmとし、他actionはHelpを除きmessageを解除して続ける（F95/D42）
4. 操作をplan/validateし、正常ならscratchへ適用。~~Operator拒否は元の入力値/型/role/MDTを維持した状態に、sourceで観測したcursor/error-help効果だけを適用する~~という全操作共通の解釈はF76/D35で訂正する。文字そのもののplan拒否は旧値/型/role/MDTを保持する（D7）。文字受理後の完了・離脱拒否は、その受理済みcandidateを保持してcursor/error-helpを適用する（D35）。局所plan失敗で既存Either欄を消さない
5. reply/effectとmasked Screen/statusを同一Ledgerで生成し、全成功時commit。資源/不正/未対応/投影失敗は元Frame/aux/keyboard/pendingを維持しErr。後続送信失敗でのcloseはSession/wireの責務

Ignoredも実際の結果を明示し、成功した文字入力として数えない。operator拒否は`Rejected(Operator(code))`とerror-help要求GDS（flag1=1/flag2=0/opcode0/body[0,code]）を返す。error_help=true/error_mode=false。Encoding/ReturnCapacity拒否は値を保持しAlarmを返すlocal拒否で、実測していないhost error番号を創作しない。

### 文字編集
- 既存fieldを動的input範囲で探索し、欄外error5/bypass error5/I-O error4、shift別文字種/signed sign slotを確認する。数値error9、alpha8、digits36、signed16/17等は既存静的語彙と原典を対応させる。入力ごとのplain符号化はsession codecの置換0を要求する
- 幅はF28の実測legacy判定とUnicode canonicalを分離。non-Unicode補助scalarは全UTF16を調べ、native codecが真正DBCSで表現できる場合だけTwoで入力する。37/273のsource例外はnative panic目標にしない
- Unicode欄はnonzero FCW CCSIDというsource分類で、replyはUTF16BE。fieldCCSID値をUTF16以外のencode_ccsid_textへ機械的に渡さない。BMP narrow One/wide Two、補助scalar Two。受信WireUnitsがFourという既存規則を変更しない
- Unicode入力のHost fallbackはF47–49のuni2sb/uni2db/補助pairの入力専用数値tableから取り、WDSF受信fallbackを流用しない。実測converter例外はfixed Encodingで拒否し、glyphの片割れやpanicを生成しない
- case変換はsource順の限定codepage変換、monocaseかつnarrow/非microに1unit uppercase。F21の1190pairを数値factとして使い、String.to_uppercaseによる展開をしない。非monocase930の小文字を勝手に大文字にしない
- Only/Pureはwideのみ。Eitherは先頭位置でだけSBCS↔DBCSを切替え、必要SOSIと内部nullを作る。switch前に文字/codec/fit/returnを検査し、拒否で元欄を消さない。Openは局所SOSI runの挿入/閉鎖/隣接runの結合・残りspace処理をplanにし、影響外cellを変更しない
- private EditPlanは上書き/挿入/削除/消去対象spanと必要空きを決める。physical trailを単独文字と扱わず、UTF16片割れやSOSI不整合が残る変更をしない。移動/コピーは対応するglyph cellの意味/role/属性を保ち、NLSは移動先の元物理位置に保持して消去でも残し（F58/D27）、書換後にfield marker/effective属性を同期する。Unicode roleだけ古い位置へ残すsource差はD7で修正する
- insertはF53/F55のfullend拒否とsigned予約slot/完了cursorを区別し、Unicode signedのwide展開では旧signを新sign slotへ保持する（実測情報損失例外D26）。末尾Null/space/U+3000の空きを使い、SOSIは空き扱いしない。欄末尾から先へ可視文字を押し出さない。Unicodeの動的input_lenは宣言内で再計算し、wide展開は宣言領域を越えない。fit不足はoperator18。上書きnarrow↔wideと第2物理桁編集はglyph/span全体へ閉じ、scalarの片割れを残さない
- 編集でFFW MDT、物理MDT、独立masterを対応箇所で更新する。start0はphysical前置属性が存在しないが、利用者による変更でmaster=trueになる。read-only snapshotからMDTを再推測しない
- Unicode欄はD25の意味prefixと追加scalarの全UTF16が返却要求unit数に収まるかcountしてから適用する。Scalar supplementary Twoは動的入力範囲でも2unitを消費し、ScalarFFFFと受信FFFF fillerを区別する。Delete/eraseは既存上限外値の回復に使える。nonUnicode欄のREADはsourceと同じくmaxReturnを無視する（F37/D15）。raw null/spaceの扱いとtrimはREAD種別ごとに別。追加文字が返信時に失われる編集はReturnCapacityで拒否する

### 移動・消去・欄完了
Tab/BackTab/方向/Home/End/Newline/MoveToは既存native navigation/Progressionと実roleを使う。欄離脱時はmandatory-fill→modulus、失敗時は元欄startへcursor/error20/21。単なるcaret移動とfield完了は分ける。Homeはhomeと同位置ならRecordBackspace AIDのsource規則に従う。

Deleteはcursor glyph幅だけ詰め末尾をnull、Backspaceは前glyphへ移ってDelete、eraseは対象glyphを閉じた位置からlogical endまで。Only/Either-activeのSOSIを残し、Pureのpairを保つ。EraseInputはmodifiedなnonbypass欄だけ、EraseFieldは現在欄、EraseEOFは現在位置以後。旧FFW MDTとphysical bitの差を失わない。

FieldExit/Plus/Minusはmandatory-entry(33)/fill(20)/minus条件(22)/SOSI位置(101)を検査し、未完了部分をnull化、signed signを除外して右寄せ・zero/blank fill、minus符号/overpunchを更新し、runtime exit_readyとfield_exitedをsourceの時点で更新する。完了後auto-enterならEnter、そうでなければ次input欄へ進む。Dup/FieldMarkはFFW許可(25)を確認し、対応one/two桁control表現を使い同じMDT/auto-enter/navigation経路へ入る。

### AID・Sysreq・error
- 既存AidKeyのexact byteを使う。F1–F24/PageUp/PageDown/Enterは欄完了検査、SOH-PF maskはglobal mandatory7の通知だけを免除し、先行helperのcursor/processed更新とcurrent欄の検査は保持する。AID32はsigned/right-zero/right-blank未完了に限定し、explicit exit bit単独を含めない（F101/D45）。一部special Aidはcursor/AIDのみ。Clear/PA/Help/Print/RecordBackspace、Attention/TestRequestのheaderはF25とDS.sendAidを目標にする
- 通常AIDはREAD無しならpending_aidへ保持しlock。READ有りならそのkindの完全返信を生成してpending_read/read_pendingを解除する。F24のfooterはpendingAidをflushした後にWCC2を進め、READ以降のcommandを返信元にしない
- error_mode中Helpはerror-help packetを作る。WECのIC/属性を除いた自身の命令payloadの先頭最大4byteはprivate message保存とは別の固定4byteへ保持し、不足は0で補い、先頭ESCでは旧値を保つ。後続commandを盲読せず、公開応答/Debug/savev2には出さない（F96/D43）。Reset/方向はsourceのerror解除と保存message subset復帰を行う。cooperative continuationがあるときはD46のMessage/Sysreq理由別契約を優先し、復帰subsetを黙って変更しない
- Sysreqは全frame snapshotを一つ確保後message rowに一時入力欄を作りunlock。Enterは末尾null除去/内部null→spaceのSysreq bodyをflag1=4/opcode0で送り、元frame/FFT/cursor/home/insert/lockを復元する。Resetは送らず復元。他Aidは元画面を復元してoperator6/error-helpへ進む
- Sysreq中の新CU/WECは原典の順にSysreqを戻してから処理。~~通常WTD/READは一時frameを即時対象とする~~という初期判断はF102–F104で撤回。WTDはSysreq解除まで待機し、READは現在physical＋resolved DS host formatを使う。Sysreq/通常messageの重なりでsnapshotを上書きしない。全復帰でPhysicalCellを保存しsourceのUnicode role喪失を再現しない

### READ返信
原則pure logical GDS（IAC二重化/EOR無し）をEffect::SendRecord(Bytes)へ返す。kindごとにcountしてmax_reply_bytes/working/work/effectを検査後、exact-capacityでemitする。GDS headerにはincoming opcode/flag2=0x80を保ち、field返信はcursor row/column（1-based）+AIDを先行する。special flag1返信はopcode0。header/dataにFFがあってもTelnet ownerで一度escapeする。

| family | 欄の選択 / 本文 |
|---|---|
| 0x06/42/72 | master=trueならF40の先頭/strict-greaterチェーンの欄をSBA無しで連結。Nullはspace。signed非Unicodeはsignを除き負digit overpunch |
| 0x07/09/52/82/83 | modified欄をF40のFFT先頭/strict-greater列挙でSBA付き。末尾Null除去。09/52だけ内部Null→space/sign除去と負overpunch、他は内部Null/sign維持。UnicodeはTD＋UTF16BE byte長＋本文 |
| 0x72/83 | 実command地点でAID0の即時返信。latch差はF22に一致 |
| GDS0x06/07 | 後続commandsの前にAID0で返信。GDS6のread_imm6と7のclear差を保持 |
| 0x62/66 | active HostPlaneを平文返信。current host=u8なのでsource highbyte print変換の対象を偽造しない |
| 0x64/68 | 各行末null/NLS無しをtrimし、NLS命令＋byte、logical rowFFを1個。最後の空行も行境界を返す |
| 0x6A/6C | F19/F32/F41–43のneutral grid用構造を同じlogical formatterで返す。6Cの非最終rowのNLS tailは実測情報保持例外としてtrimを延長し、最終rowのfull-width/marker-before/trim由来lengthはSourceどおり保持する。未受理の非zero gridをsupportとしない |

READはglobalField/input navigationと別の列挙。bypassを一律除外しない。current受理外continued/resequenceはUnsupportedで返信を生成しない。Unicodeはfield startからsemantic scalar/真正WireUnitを走査しtrailを重複emitせず、受信のFFFF fillerを除く。既定budgetは宣言byte長、maxReturnがあればその要求unit数を満たすまで実physical owner内を走査する。宣言末尾より先も読むF29の正常目標を保ち、実physical_lenを越えたらReplyCapacityでrollbackする。無制限の隠しcapacityや未所有セルを捏造しない（D15）。scalarの片割れ/収まらないnon-nullはReturnCapacity相当の固定DisplayErrorでrollbackし、無断trimしない。inbound真正WireUnitに既存unpaired unitがある場合はそのunitを保持し、利用者Scalarと混同しない。

GDS opcode13..17も原典F22と同様に対応commandへ渡す。全commandを無条件成功にせず同じparserでunsupported判定する。READ→WTD→READは2つの異なるstateからの返信。message wait/resumeで既に出したprefix返信を再送しない。

### 状態寿命・保存
masterは初期/CU/clearFormatでfalse、通常modified SF（start0を除く）/利用者変更でtrue、MDT resetは残存modifiedへ再計算（empty tableでは保つ）。exact SFのunmodified化だけでfalseへ戻さない。runtime exit_readyはstart>0/modified/derived requires_exitで初期true（F38/D16）、field生成/reuse/保存で独立保持し、FFW宣言bitから毎回導出しない。

ネット保存はnative current-only v2。既存48/12/17構造の具体的な拡張bit/layoutをarchitectureで固定し、size計算/validator/count/emit/restoreを同時変更する。旧v1を受理する分岐・migration flagは無し。保存runtime exit flagをrestoreし、masterは`現在master OR 保存master OR（start>0の復元modified欄がある）`へmergeする。start0 modified欄だけでは自動でtrueにせず、start0での利用者入力はsaved master=trueで保持する。partialでは範囲外cells/current masterを保持し、global fieldsは既存native subset規則どおりsnapshotへ戻す。field_exited/error_help/Sysreq自体をネット保存へ入れない。

## ドメイン固有の考慮
ACS jar/decompile/Java own-probe/source cloneはscratchだけに置き、製品/通常試験へJava/ACS/Nodeを要求しない。参照コメントはクラス/メソッドとwork decisionの索引で、自分の言葉で書く。数値observationsは合成のみ。actual画面/入力/返信/hash/host固有名詞/秘密を追跡へ入れない。

GUIは今回新設しない。Linux/Windows compiled probeはNode無しPATHから同じsynthetic操作/返信を比較し、正規Rust APIを通す。liveはF18のRAM-onlyゲート方式を再利用しRustも同じincoming/localX/Enterで比較する。転送meter gate後0を要求し、host受理/サインオン/実UIと呼ばない。共有Windows GUIが必要になった場合のみユーザー操作との干渉を解決してnative smokeを直列実行する。

## エラー処理 / 異常系
- Err: Busy/位置不正/不正保存/予算/未対応/意味返信容量超過/内部不整合。すべてcall前の私有状態とauxを保持。ContinuationFailedは既存fatal分類を維持
- Domain rejection: Operatorは規定通知/cursor/helpをcommitし、先行して受理した文字があればそのcandidateを保持する（D35）。文字planのEncoding/ReturnCapacityは値を保持するlocal明示拒否。いずれも入力文字/候補Hostをerrorへ入れない
- Expected gates: Locked/AwaitingHelp/HostErrorをIgnoredとして返す。未対応キー/拡張をIgnoredへ変えない
- 全算術/array/span/encode/GDS長をchecked。source固定4000/200bytebufferのpanicを移植しない。強制上限不足は割当前に拒否する
- 辞書/uppercase/幅tableはimmutableな数値fact。mutable logger singletonや旧Node依存を増やさない

## 検証方針
source正常数値fixtureはentry間keyProcessedを除きnative public outcome/status/内部synthetic state/replyを比較。source例外/情報損失は別caseでnative情報保持を確認する。通常試験に必要なfixtureはnumericだけ抜出し、実機fixture化しない。

mandatory/mode/hidden/span/MDT/途中READ/WCC/保存partial/Sysreq/continue/予算を組み合わせる。exact+1overとalloc no-cloneの検査を行い、reply送出後の後段parse/投影失敗でcommitされないこと、ack失敗はfatalかつ元pending維持を確認する。回帰を「固定」と書く場合は元repoのverify-by-mutationに従いtargeted mutationを記録する。

全workspace fmt/build/examples/test/clippy、Linux/Windows compiled replay、既存launcher/SCS native回帰を必要範囲で実行。最終task後にcross点検、formal test/reviewを別工程で行う。OS間の試験数/fixture数/stepsを重複集計しない。

## 受け入れ基準との対応
- AC1: ユーザーのfresh native指示とresearch F1–35/内部索引を入力に、上記scope/API/Unsupported/親後続表で旧互換と完成境界を確認する
- AC2: synthetic Character/InputSequence/EditSpan/Monocase/幅数値を入力に、共通Frameでの標準編集/移動/完了/二重幅/lockとmasked公開をnative試験する
- AC3: ReadReply/ReadTiming/ReadScreen/TransportRead/AidInput/ReturnLength数値を入力に、完全SendRecordを命令地点で作る。実測info-loss差を別試験にする
- AC4: synthetic拒否/予算境界/hidden canary/全state snapshotを入力に、Err rollbackとdomain rejection/notification、費用・保存・Sysreq寿命を回帰で確認する
- AC5: ignore済み設定をprocessへ渡すF18方式の2実接続RAM測定を入力に、ACS actual/replay/native比較とpostgate0を記録し、host受理/サインオン/実UI未確認を維持する
- AC6: Linux/WindowsのRust/compiled Nodeなし/必要native smokeの実行結果と親T10未完了項目を入力に、test-result/review/後続一覧を作りtask commit履歴を残す

## 複雑度の自己評価
私有state/編集/READ/保存/継続/予算の境界を跨ぐためarchitectureを実施する。state復元subset、shared trial、exact binary layout、count/emitの割当責務を確定し、tasksを直列の意味ある検証単位へ分解する。これだけで全移行や親T10を完了にしない。


### T9で原典/実測により訂正した所有境界

F102–F106/D46–D49を現行仕様とする。ProgressはAwaitingSystemRequestResponseを追加し、Sysreq待機入力だけ累積transactionへ参加する。FormatTable(fields/navigation/cursorMove)とHostFormat三態を使い、PS編集表とDS返信表の参照関係を維持する。Sysreq復帰はcurrent geometryを維持して実physicalをspliceし、新tailを捏造しない。current/snapshot/Detachedの非表示宣言を投影へunionし、active外metadataはprivateに保持する。nativeSaved v2は復元先の実physicalを根拠にglobal metadataを検査し、未訪問tailを要求する復元は拒否する。

D51（cross補足）: WCC1のMDT reset/erase消費側もglobal欄の実physical ownerをchecked参照し、active外metadataを保持した状態でpanicしない。active caret/write境界と各WCCgroupの意味/費用は変更しない
