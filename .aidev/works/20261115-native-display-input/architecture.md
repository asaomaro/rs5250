# 設計: native入力・READの単一所有と試行境界

## アーキテクチャ概要
表示を構成するprivate Frameを入力でも使い、Screenはcommit候補から生成するimmutable出力とする。受信と利用者入力でdecoder/encoderの責務は違うが、owner/予算/投影/commit境界を共通にする（D6/D11）。新mutable public plane、旧Node adapter、初回変換器は無い。

```mermaid
flowchart TD
    C[Session または pure probe] --> R[apply_record / acknowledge_message]
    C --> I[input typed action]
    R --> T[private transaction + shared Ledger]
    I --> T
    T --> F[Frame + message + Sysreq snapshot]
    F --> E[編集 plan / 完了検査]
    F --> Q[READ count / emit]
    Q --> B[GDS builder / Bytes]
    E --> P[masked Screen + InputStatus]
    B --> X[Effects]
    X --> P
    P --> K[全検査成功後 commit]
    K --> W[caller-owned output]
    W --> N[future Session / existing Telnet escape]
```

図のSessionは後続callerを示すだけで今回実装しない。input経路は受信WCC/EOR処理を無条件に呼ばず、共有するのはowner/予約/最終投影/commitだけである。文字入力だけでpending WCC2やhost unlockを新規に実行しない。

## コンポーネント / モジュール
| module | 所有する責務 / 依存 |
|---|---|
| `datastream/input.rs`（public） | InputAction/InputKey/Outcome/Statusと安全Debug、DisplayState.inputのgate/dispatch。入力text cache無し |
| `datastream/transaction.rs`（private、新設） | TrialのFrame/message/Sysreq/Effects/Ledgerを所有、元retained計算/clone・aux費用・最終projectionとcommit補助。Pendingのtape/累積Ledgerは既存apply owner |
| `datastream/input/edit.rs` | field所属、上書き/挿入/削除/消去、局所EditPlan、SBCS/DBCS/Unicode物理span操作。private Frameのみを変更 |
| `datastream/input/character.rs` | session codecの真正表現、Unicode legacy fallback、legacy/Unicode幅、monocase。public static checkerの丸呼びはしない |
| `datastream/input/tables.rs` | F21/F28/F47–49のimmutable numeric uppercase/legacy幅/入力専用Host fallback。既存canonical unicode_widthを共有し、同じtableの複製を避ける |
| `datastream/input/navigation.rs` | 方向/Tab/BackTab/Home/End/Newline/MoveTo、欄離脱とexit flag。既存screen navigationのpure primitiveをshared budget版へ抽出して使う |
| `datastream/input/validation.rs` | mandatory-fill/entry/right-adjust/Mod10/11/sign/dup/auto-enterの実操作前検査。screen文字種/checksum primitiveの同一ownerを使用 |
| `datastream/input/aid.rs` | typed AidKey→通常pending/READ/SOH-PF/special header、operator rejection/error-help/Reset、Sysreq送出 |
| `datastream/input/sysreq.rs` | SysreqSnapshotのcount/clone/overlay/復帰、CU/WEC受信からの解除。Message subsetやネット保存を流用しない |
| `datastream/reply.rs` | READ時点のfield/screen/grid-neutral count→emitとheader構築。既存GDS builder/Bytesを使いTelnet bytesを作らない |
| 既存`apply/control/write/field/text/projection/frame/saved/limits/effects` | new runtimeと完全返信を既存opcode/command/WCC/継続/保存へ接続する。field metadataと既存表示処理のownerはここに残る |
| `screen`のprivate primitive | navigation/文字種/checksum等に累積budgetを受け取る内部variant。公開call-local query/static APIは引き続き独立queryで使える |
| `examples/display_probe.rs` / tests / docs | 有界synthetic action/replyとRAM live比較、Node無しcompiled replay、公開契約の説明。実際のhost画面/返信をfixture化しない |

小さなhelperを無意味に別fileへ分けないが、edit/reply/transactionは互いのfield textを複製しない。実装が上表より小さければ同責務を同module内sectionへまとめてよい。列挙した責務を二箇所で所有しない。

## インターフェース / データモデル
### 公開型とprivate結果
Designのtyped型を使い、InputKeyは`Left/Right/Up/Down/Tab/BackTab/Home/End/Newline/ToggleInsert/Backspace/Delete/EraseEof/EraseInput/EraseField/FieldExit/FieldPlus/FieldMinus/Dup/FieldMark/Reset`を列挙する。OS keycodeやJava番号は含めない。InputAction::Aidは既存37AidKeyを受け、Homeは必要なときRecordBackspaceへ委譲する。

公開InputOutcomeはdispatcherのJava boolを再現するためのものではない。InputApplied.appliedはScreen/effects/progress/statusを一組だけ持つ。InputStatusはcursor/locked/insert/awaiting_help/sysreqの固定metadataで、secret/符号化候補/MDT内容を公開しない。DisplayState.input_statusは無割当の現在値。入力charはcustom Debugで値を隠す。

`DisplayError::ReplyCapacity`を新設しREAD中の返却意味長超過を表す。ContinuationFailureにも同固定variantを足しfatal wrapperで値を失わない。入力側で同じ原因を事前検出した場合はdomain Rejected(ReturnCapacity)。未対応editor/field/replyは既存UnsupportedFeatureへ固定variantを追加する。動的error stringやscalar byteを持たない。

### private Frame / Aux
Controlsに独立master_mdt/field_exited/error_help/error_during_sysreqと保存lockを置き、aidをpending_aidへrename。FrameFieldはspec/either_active/exit_ready。WECのerror先頭4byteは独立`ErrorText([u8;4])` wrapperで、derive Debugにpayloadを含めない。必要時だけ存在する値はOptionにし、zeroをpresence sentinelへ流用しない。

~~Auxへerror textもまとめる~~初期案はT8/D43で採らず、ErrorTextはlive Controlsに固定保持する。`Aux`はmessage/sysreq/host formatのprivate ownerとする。Pendingは従来同様DisplayState側が一つ所有する。SysreqSnapshotは`Frame`の全cell/実inactive/globalfields/navとhome/cursor/insert/lockを保持するが、復帰は次表のsubsetを明示してmoveする。restoreしないControlsをsnapshotから一括代入しない。

| 状態 | Sysreq復帰 | WEC ack/Reset | Nativeネット復元 |
|---|---|---|---|
| physical cells / roles | snapshot active+inactiveを復帰 | 保存したmessage regionだけ | 保存regionだけ、範囲外現在cellは保持 |
| geometry/globalfields/nav | current geometry維持、選択snapshot表を復帰（D47/D48） | 現在のまま | payload geometry/globalfields/nav |
| cursor/home/insert/lock | snapshot subset | 既存messageのhomeのみ、cursor/insert/lockは現在 | 既存Selected subset |
| master_mdt | current OR snapshot.master | 現在のまま | current OR saved OR(start>0の復元modified欄) |
| exit_ready | snapshot fields | 現在fields | payload fields |
| pending_read/pending_aid | currentのまま（source type3 subset） | 保存pending_read=42だけ42/Aid0へ復帰 | payload subset |
| field_exited/error_help/opcode/latch/PF | sourceの各解除/既存subsetを明示して現在へ作用 | field_exited/opcode/PF/latchは現在保持。cooperative ackはerror_mode/error_helpだけfalse | ネット保存subsetに無いものは現在 |

Sysreqを開いた直後はsnapshotが一つ、現在Frameは一時FFT/blank message rowを持つ。~~通常WTD/READはoverlayを即時使う~~という判断はF102–F104で撤回し、WTDは理由付き待機、READはDS表＋現在physicalを使い、CU/WEC/Reset/Enter/他Aidによる解除はowner helperを通る。messageかpendingが残る状態から新Sysreqを重ねることは固定UnsupportedFeature::NestedMessage/Busyでrollbackする。Sysreq中WECは先にsnapshotを戻してからmessage保存するので二重snapshotにならない。

### 共通transactionとcommit
TransactionはFrame/Auxを候補所有しLedger/Effectsを持つ。受信はinput GDS prelude→command→WCC footer→翻訳/finalize→投影、ackはsaved subset復帰→残commandを同じLedgerで再開、inputはgate→plan→edit/Aid→attribute finalize→投影である。

`finish_input`と`finish_record`は同じpublication helperへ必要な候補を渡すが、前者はcontrol::finish/end_of_recordを呼ばない。入力でalready-decoded Translated/rolesを書いた後にhost fallbackから再翻訳しない。既存dirtyがあれば元のsource時点で解決してから編集し、semantic値をhost逆変換で上書きしない。

Pendingがあるinputはclone前Busy。ackではPending.ledgerをcloneし、auxの増減/新scratch予約をその累積へ加える。前prefixのSendRecordはcallerへ一度返した所有物なのでPendingへ再保存/再emitしない。Errではowner swapを行わず、Ack Errだけfatal_continuationへ包む。operator拒否を返す場合は通常Rejected resultであるため、通知/metadata/projectionが全て成功してからcommitする。文字受理後の離脱拒否では受理済みcandidateを保持してcursor/operatorだけ変え、旧値へ戻さない（F76/D35）。Rejectedを一律rollbackへ変換しない。

### EditPlanと文字表現
Planはmutable private stateを変更せず、対象field index、元cursor/typed form、変更span、シフト量、replacementの必要量、更新MDT/型/exitを固定する。単一scalarのUTF8/UTF16/codec候補はstackへ保持し、codecがVecを返す場合は最大owner出力量をreserveしてから呼ぶ。variable edit bufferが必要な場合は宣言span内のexact cell数を事前予約する。全欄textを二重保持する恒久cacheは作らない。

spanはOne/Two/Fourという実roleから決め、利用者scalarのTwoと受信WireUnit pairのFourを区別する。Scalar(U+FFFF)とincoming filler WireUnit(0xFFFF)も別型のまま扱う。全cell移動で意味/Host/DBCS/Unicode/属性を同期し、入力時のNLSだけはF58/D27に従い元の物理位置へ保持する。old markerが上書きされる場合は既存attribute propagation helperを使い、shift後のfield spec境界とfield kind markerを再同期する。

Openの変換はSO/SI・現在glyph/隣接glyph・欄末尾の有限分類から局所patchを計画する。SBCS→DBCSは必要ならSO+pair+SI、隣接open runがある場合は不要な境界だけ除去/再配置する。DBCS→SBCSは残る左右runを閉じ/開き、削除で孤立trailを残さない。synthetic単文字matrixのhost bytes/cursorを目標にし、enumの幅だけ合わせて本文が異なる実装を合格にしない。

Unicode欄では編集後semantic UTF16をcountし、default宣言byte長またはmaxReturnの上限を超える追加/部分scalarを拒否する。READ countはfield startから要求unit数を満たすまで実physical所有内を走査する（F29/F37/D15）。宣言末尾より先の正常値も返し、実所有外や1Scalarの片割れになる要求はReplyCapacityにする。nonUnicodeはmaxReturnを無視して宣言Host長を返す。all→space/modified trim等のruleはreplyの責務。legacy Host fallbackは公開glyph/Unicode replyの入力源ではない。nonUnicode plainは真正codec表現以外をEncoding拒否する。

### 完全READ count / emit
`ReplyPlan`はkind、必要body/record byte数、対象fieldの有界列挙情報だけ。本文text/rawのprivate cacheは持たない。countとemitは同じvisitor/ルール関数を使い、emit時も境界をcheckedで再確認する。raw field/screenはFrameから読む。GDS builderに渡すbody allocationと生成record allocationを同時Workingへ予約し、返却でBytesへmoveする。

ReplyBytesは各完全recordに対し`min(configured,65535)`、Working/Work/Effectsは同callの全replyを累積制限する。grid-neutralの定数構造もreal reply bytesとしてcountする。rowFF/TD/Unicode単位はlogical payloadに1回だけ置き、transport escapingを返信formatterへ入れない。header-low-byteFFもwire ownerで処理する。

受信途中にreplyが必要な直前だけ未解決text intervalをsnapshotではなく現在trialへ翻訳し、必要なattribute同期を行う。その時点のFFW/control/bodyをcount/emitした後に次commandを読む。これはincoming payloadを後から再生する二重parserではない。WCC footer pending Aidも同じreply ownerを呼ぶ。

### 現行native保存の厳密形式
Magic N5SF、header48/cell12/field17という長さは維持し、version byteを**2だけ**受理する。

| 項目 | v2の意味 |
|---|---|
| byte4 version | 2のみ。1その他はInvalidSavedPayload |
| header offset30..31 BE flags | bit0 insert / bit1 lock / bit2 cursor_move / bit3 navigation / **bit4 master_mdt**、その他bitは拒否 |
| field最後byte（offset16） | bit0 either_active / **bit1 exit_ready**、その他bit拒否。either_activeはEither欄のみ |
| cell12 | 既存scalarと真正wireunitの別tag、NLS/DBCS/Unicode/Host/属性/MDTを維持 |
| Selected | pending_aidのrenameとmaster追加。field_exited/error_help/error text/Sysreq/latch等は追加保存しない |

count/emit/validator/restoreとmalformed testsを同時変更する。以前のv1 fixtureを読み込むためのadapter/分岐/自動rewriteは無い。旧形式拒否の試験は一つのcurrent-only guardを検査するためであり、旧製品のfixture/互換試験群を持たない。生成したv2を通常restoreし、部分snapshot外の変更/current masterを維持するroundtripを確認する。

## 処理フロー / シーケンス
```mermaid
sequenceDiagram
    participant C as Caller
    participant S as DisplayState
    participant T as Private trial
    participant R as Reply owner
    C->>S: input(Character / Key / Aid)
    S->>S: Busy / sizes / original retained
    S->>T: bounded clone and Ledger
    T->>T: gate / validate plan
    alt accepted edit
        T->>T: apply all physical spans / MDT / caret
    else operator rejection
        T->>R: fixed error-help header/body
        R-->>T: SendRecord(Bytes)
    else Aid with READ
        T->>R: count then emit current Frame
        R-->>T: SendRecord(Bytes)
    end
    T->>T: finalize attrs / masked projection / status
    T-->>S: candidate and caller-owned result
    S->>S: commit owner swap
    S-->>C: InputApplied
```

中途の資源/未対応/不正/投影失敗はcommit矢印へ到達しない。Rejected resultのerror notification生成が失敗した場合もErrになり元状態を維持する。

## 費用と検査順
1. preflight action/GDS長/座標/Pending、0 Commands等は割当前に拒否
2. original retainedを確定。transaction cloneはFrame arrays・message・Sysreqの全動的実len＋headerを課金
3. 全探索/codec/table/format/checksum/edit countは同一Work。公開call-local navigation/validationを繰り返してresetしない
4. EditPlan variable buffer、Sysreq新snapshot、reply body+record、Effect配列置換、projection配列を各割当前にreserve
5. 新retainedはlive Frame＋Aux動的量＋one shared Pending tape/partial。snapshotがFrame headerを二重に含めないよう、array bytesとbox/headerを明示して数える。plain inner Frameのscratchが使うDisplayState header費用はsnapshot用countで流用せず、logical定義を一つへ集約する
6. count/emit/最大/最小/overflowは共通関数で検査。原典の固定array不足を再現しない

## 設計判断
D11の共有trialを採る。helperごとに別budgetを作る案、独立input Frameでscreenを置換する案、Sysreq復帰で全Controlsをclone復元する案は、累積費用/現在runtime/READ時点を失うので退ける。current-only v2を採り、過去readerを保持する案はユーザーの新規製品方針に反する。

Sourceの値を失うケースを「幅が違ってもたぶん同じ」で処理しない。正常numeric matrixとD7の情報保持差を明示して別assetへ分ける。source正常を壊す変更が測定で必要になった場合はrootが一次/実測を再確認し、design/decisionを同期してから実装する。

## tasks への申し送り
構造上の順序は共有trial/Status/予算 → 新runtime/保存v2 → field READ → screen READ/受信時点 → 文字基盤/標準編集 → 移動/完了/検査 → AID/error → Sysreq/横断寿命 → probe/docs/両OS/live確認。循環するfield READとAIDはprivate helperで結び、未公開のplaceholderを最終成果として残さない。

各taskの中間状態はbuild/test可能にし、未実装の公開inputをAccepted空効果として置かない。task開始時に受け入れる入力を明示Unsupportedから実装へ進めるか、全inputが揃うtaskで初めて公開する。task別local commit後だけ次へ進み、全task後にcross/test/reviewを実施する。親T10へ残すのはSession/transport/trace/PrinterSession/UIと明記したcontinued/wordwrap/nonzero grid等。今回の完了を移行全体完了へ拡大しない。


## T9確定補足（旧判断より優先）

- D46: private Wait/Pending reason Message/Sysreq、Progress::AwaitingSystemRequestResponse、既存累積Ledgerによる入力/同trial再開。通常Busyを全体に緩めない
- D47: FormatTableとHostFormat Current/SysreqSnapshot/Detached。host CF/SOH/READとPS SF/WCC1/editor/projectionを区別、明示sync箇所だけownerを同期
- D48: current geometry/既存新tailを保持するphysical splice、private physical-bound validation/public fully-active metadata、context-bound v2 self-save。Source例外/inactive情報欠落は通常parityと分ける
- D49: 実在する3表のnonDisplay unionとactive clip/whole-glyph。probe全宣言digestはT10観測側metadata保持で別実装

- D50: Working既定32 MiB、27x132の130文字/Enter/同trial再開を同一累積Ledgerで完走。RSSとは異なり、明示小上限/0を保持する

- D51: reset_mdt/erase_oneの本文/physical MDTもFrame::physical/physical_mutへ統一し、T9のglobal inactive ownerと既存WCCconsumerを同期する。active caret/query境界は別に維持する
