import type { ParsedScrollBar, ParsedGridLines, ParsedSelectionField, ParsedWindow } from "../protocol/wdsf-parser.js";
import type { ContinuedPart, DbcsFieldType, SelfCheckKind, GuiSelectionField, ScreenSnapshot, WriteExtent } from "./types.js";
/**
 * 内部セル: 属性バイト or 文字（Unicode）。null = 未設定（既定属性の空白）。
 * charKind は so/si/dbcs-lead/dbcs-tail を保持（既定 sbcs。DBCS の桁位置維持に使う）。
 */
type CharKind = "sbcs" | "so" | "si" | "dbcs-lead" | "dbcs-tail" | "unmappable";
export type InternalCell = {
    type: "attr";
    byte: number;
} | {
    type: "char";
    char: string;
    charKind: CharKind;
    rawByte?: number;
    /**
     * **ワイヤへ書き戻すときの元バイト。表示には使わない。**
     *
     * `rawByte` は表示（カタカナ表示モードの再解釈）にも使われるので、そこへ載せると
     * 化ける値がある——オーダー 0x1C / 0x1E はその例で、受信した文字バイトではなく
     * オーダー自身の識別バイトなのに半角カナとして読み直されてしまう
     * （`wtd-applier.ts` の `ORDER.UNKNOWN_1C` の注記）。
     *
     * 一方 ACS は `PS5250.addChar()` が 0x1C をそのまま `HostPlane` に入れ、
     * READ SCREEN 応答（`DS5250.processReadScreen` が `getBuffer()`＝`HostPlane` を返す）で
     * **0x1C のまま送る**（`20260920-restore-screen-parity` research F3・F4）。
     * 表示と送信で要る値が違うので、送信用だけをここに分けて持つ。
     */
    hostByte?: number;
    /**
     * **死んだ桁**（ACS の DBCSPlane 8。継続した O 欄の編集が区間の終わりに残す、字を置けない桁）。バイトとしては NUL（`cellAt` は null を返す）だが、
     * 次の詰め直しで**捨てられる**（空きと違って中身にならない）。ホストが画面を書き直さない限り AID のあとも残る（実機の ACS のコア
     * `scripts/acs-probe/cont-o-dead-kept.txt`）。書き込み・消去でセルごと置き換わって消える
     */
    dead?: true;
} | null;
/**
 * `restoreScreen()` の結果。
 *
 * `payload` は **SAVE 応答としてこちらが送った本体**（`ESC 0x12` の後ろ）。ホストは RESTORE で
 * それをそのまま返してくるので、呼び出し側（`wtd-applier`）は**同じバイト列が続いていれば
 * その長さぶん読み飛ばす**——読み飛ばさないと、自分が送った WTD を「次のコマンド」として
 * 適用し、打鍵と MDT を潰す（`20260920-restore-screen-parity` decisions D2・research F10）。
 */
export interface RestoreResult {
    restored: boolean;
    payload?: Uint8Array;
    /** 退避した画面が待っていた READ のコマンドバイト（ACS `Save5250Net.SavePendingRead`） */
    readCommand?: number;
    /** 退避の時点で READ が出ていたか（ACS の `pending_read` が 0 でないか。RESTORE で戻す。`20260927-sysreq-line-hold`） */
    readOutstanding?: boolean;
}
export interface InternalField {
    startAddr: number;
    length: number;
    ffw: number;
    /** フィールド直前の属性バイト（hidden 判定に使う） */
    attrByte: number;
    mdt: boolean;
    /** DBCS フィールド種別（FCW 由来。undefined = SBCS） */
    dbcsType?: DbcsFieldType;
    /** 自己点検欄の検査方式（FCW 0xB140/0xB1A0 由来。undefined = 検査なし） */
    selfCheck?: SelfCheckKind;
    /** 継続入力フィールドの区間の役割（FCW 0x8601/0x8603/0x8602 由来。undefined = 単独欄） */
    continued?: ContinuedPart;
    /** カーソル送り先の欄番号（FCW 0x88nn 由来。undefined = 画面順どおり） */
    cursorProgression?: number;
    /** **再順序付けの次の欄の番号**（FCW 0x80nn の nn。0xFF で鎖の終わり。ACS `Field5250.nextResequence`）。立つときだけ付与 */
    nextResequence?: number;
    /** **透過の欄**（FCW 0x84xx 由来。ACS `Field5250.transparentField`）。送るときにヌルも符号も加工せず生のバイトで送る。立つときだけ付与 */
    transparent?: boolean;
    /**
     * **語送りの欄**（FCW 0x8680 由来。DDS の `WRDWRAP`）。打鍵・削除のあと、行末で語を次の行へ送る（ACS `PS5250.processWordWrap`。web-ui の `wordWrap.ts`）。
     * 欄が 1 行に収まるとき・継続欄は立てない（ACS `Field5250` は行に収まる欄では `WrapField` を下ろす）。立つときだけ付与。
     * 語送りは空きの桁（NUL）を語の間の詰め物に使うので、この欄の値は**途中の NUL と実空白を区別して**返す（`fieldValue`）
     */
    wordWrap?: boolean;
    /**
     * **E（either）欄がいま全角（DBCS）の状態か**（ACS `Field5250.EitherFieldDBCSOn`。`20260927-either-field-mode`）。
     * 欄の中身から毎回求める値ではなく**欄ごとに持ち続ける状態**——ACS は欄を消しても SO/SI を残して DBCS のままにする。
     * 立つのはホストが欄の先頭に SO/SI を書いたとき（`setShift`）と、全角で始まる値を書いたとき（`setFieldValue`）。
     * 下りるのは半角で始まる値を書いたときだけ。同じ位置の欄の定義し直し（SF）では残り、CLEAR UNIT で欄の表ごと捨てたときに消える
     */
    eitherDbcsOn?: boolean;
}
/**
 * 5250 画面バッファ（design: 画面モデルが唯一の真実。Unicode セルのみ保持）。
 * アドレスは 0 始まりの線形（addr = row*cols + col）。対外は 1 始まり row/col（snapshot で変換）。
 */
export declare class ScreenBuffer {
    rows: 24 | 27;
    cols: 80 | 132;
    private cells;
    private fields;
    cursorAddr: number;
    systemMessage: string | undefined;
    /**
     * **WRITE ERROR CODE が届くたびに増える通し番号**（`systemMessage` と対）。同じ文言のエラーが
     * もう一度来たことを UI が見分けるため——ACS はホストのエラーのたびにエラー状態に入る
     * （`DS5250.processWriteErrorCode` → `setErrorMode(true)`。`20260921-host-error-mode`）。
     * 画面バッファを作り直しても重ならないよう、番号はプロセスで通しにする（`nextSystemMessageSeq`）。
     */
    systemMessageSeq: number | undefined;
    /** WRITE ERROR CODE のメッセージを重ねる位置（`ScreenSnapshot.systemMessageArea`）。届くたびに上書きする（0x21 はメッセージ行の 1 行全体） */
    systemMessageArea: {
        row: number;
        col: number;
        width: number;
    } | undefined;
    /**
     * SOH が申告したメッセージ行の行番号（1 基点）。申告が無ければ最下行（ACS `DS5250` は初期値・`processClearFMT` で画面の行数にする。`resetMsgLineRow`）。
     * `systemMessage` をいつ捨てるかの判定（`clearSystemMessageIfTouched`）と WRITE ERROR CODE の位置（`systemMessageArea`）に使う
     */
    private msgLineRow;
    /** 拡張 5250 GUI 構造体（WDSF 由来）。id は生成順の連番 */
    private guiSelections;
    private guiWindows;
    private guiScrollBars;
    private guiGridLines;
    private guiIdSeq;
    /** 代替（ワイド）画面の許可サイズ。CLEAR UNIT ALTERNATE で切替える（27x132 端末のみ） */
    private readonly alternate;
    private committedWrite;
    private pending;
    constructor(opts?: {
        primary?: "24x80";
        alternate?: "27x132";
    });
    /**
     * レコード適用の開始を伝える（`applyDataStream` の入口から呼ぶ）。
     *
     * 直前のレコードで何か起きていれば、ここで確定させてから作業用を作り直す。
     * **確定を行うのはこのメソッドだけ**——読み取り側で確定すると、レコードの途中で
     * 読まれたときに前半の記録が確定へ流れて後半だけが残る（記録が静かに欠ける）。
     */
    beginRecord(): void;
    /**
     * 直近レコードの書き込み範囲。
     *
     * **純粋な読み取り**（状態を変えない）。レコード適用の途中で読めば、そこまでに記録された分を返す。
     * まだ何も記録されていなければ前回のレコードの確定値を返す（窓を描くレコードと入力を待つだけの
     * レコードが分かれて届いても窓が消えないようにするため）。
     */
    get lastWrite(): WriteExtent;
    /**
     * **いま適用中のレコードが、画面を書いた（クリア・復元を含む）か。**`lastWrite` と違い、何も書かなかったレコードでは前回の確定値ではなく
     * `false` を返す（応答だけのレコード——WSF・READ SCREEN 系——が画面イベントを出すかの判定用。
     * `20260921-negative-responses` の節目 10 の独立点検 A-S1 の関連）。純粋な読み取り
     */
    get wroteInThisRecord(): boolean;
    /** 線形アドレス 1 セルを書き込み範囲へ含める */
    private noteWrite;
    /**
     * 画面全体のクリアを記録する。
     *
     * **矩形は捨てる**——クリアでセルもサイズも作り直されるため、それ以前の座標は意味を失う
     * （CLEAR UNIT ALTERNATE では桁数まで変わる）。判定側は `cleared` を先に見るので、
     * 同一レコード内でクリア後に書かれた分だけが矩形に残ればよい。
     */
    private noteClear;
    /**
     * 線形範囲 `from..to`（両端含む）を書き込み範囲へ含める。
     *
     * **ループを増やさないため矩形へ畳む。** 行をまたぐ範囲は途中の行を端から端まで通るので
     * 全幅に触れたものとして扱う（外接矩形なのでこれで過不足ない）。
     */
    private noteWriteRange;
    get size(): number;
    /**
     * **文字セル・サイズだけを変更する共通処理。GUI 構造体には触れない——呼び出し側の責任。**
     *
     * `clearUnit()` も `clearUnitAlternate()` も**窓・選択フィールド・スクロールバーは閉じる**
     * （`closeWindowsAndSelections()` を各自で呼ぶ）が、**罫線の扱いだけが違う**:
     *
     * - `clearUnit()`（0x40）は罫線も残す（`closeWindowsAndSelections()` は罫線を触らない）
     * - `clearUnitAlternate()`（0x20）も罫線を残す。CLEAR UNIT ALTERNATE は SFLCTL の
     *   再描画のたびに何度も送られてくる（実機・YB0270R で確認。KSN20 罫線が
     *   「一度描かれた直後に消える」不具合の原因だった）。罫線は WDSF の専用コマンド
     *   （Clear Grid Line Buffer 0x61・GRDATR/GRDLIN 主構造の flag1 bit0 等）で
     *   寿命管理されているので、ここで消す必要はない
     *
     * ~~罫線ごと消すのは `clearGui()`（REM_ALL_GUI_CONSTRUCTS 専用）だけ~~——ACS は 0x5F でも罫線を残す（`removeAllGuiConstructs`）。罫線を消すのは 0x60 の消去の指定・0x61 の矩形・窓
     * ここでは全員に共通する「文字セル・サイズ」の変更だけを行う。
     */
    private resize;
    /**
     * **最後に作った窓**の番号（ACS `ENPTUI5250.enpwindow`）。作るたびに替わり、その窓を消す・窓を全部閉じると無くなる（前の窓には戻らない）。
     * 退避と復元で持ち回る（ACS の退避を挟んだ後の `enpwindow` は未確認）
     */
    private currentWindowId;
    /**
     * **直近の窓のカーソル制限を外す**（WDSF 0x52。ACS `ENPTUI5250.unrestrictWindowCursor` は `enpwindow`＝最後に作った窓に掛ける）。その窓が無ければ何もしない
     */
    unrestrictWindowCursor(): void;
    /**
     * **REMOVE ALL GUI CONSTRUCTS（0x5F）**: 窓・選択欄・スクロール・バーを外す。**罫線は残す**（ACS `ENPTUI5250.removeAllGUIConstructs` は罫線の置き場に触らない。
     * 実機の ACS のコア・DSM の GRIDLIFE の G5。`20260928-grid-window-hole`）。~~罫線ごと消す（`clearGui`）~~
     */
    removeAllGuiConstructs(): void;
    /**
     * **窓・選択フィールド・スクロールバーだけを閉じる（罫線は残す）。**
     *
     * `clearUnit()` から使う。実機（PB1000R）のトレースで、CREATE WINDOW の窓を素の
     * CLEAR UNIT だけで暗黙に閉じることは確認できたが、**罫線（GRDATR/GRDLIN）まで
     * 一緒に消えることは確認していない**。むしろ罫線には専用の寿命管理コマンド
     * （Clear Grid Line Buffer 0x61・項目ごとの erase フラグ）が別にあり、実機トレースでも
     * KSN20 の罫線を描いた**同じ画面構築の中で**後続の（OVERLAY を付けない）レコードの
     * 書き込みが CLEAR UNIT を伴って送られてきた——ここで罫線まで消すと、その画面では
     * 罫線が最終的に一切表示されないことになる（S9R167D で確認: 罫線を描いた直後、
     * 同じレコード内で CLEAR UNIT が来て消えていた）。ACS はこの罫線を表示し続けるため、
     * 窓を閉じる効果と罫線を消す効果を分けた。
     */
    private closeWindowsAndSelections;
    /** DEFINE SELECTION FIELD を GUI 選択フィールドとして登録（位置は 1 始まり row/col） */
    addSelectionField(parsed: ParsedSelectionField, row: number, col: number): void;
    /** CREATE WINDOW を GUI ウィンドウとして登録 */
    addWindow(parsed: ParsedWindow, row: number, col: number): void;
    /**
     * **窓が占める範囲を空白にする。**
     *
     * ホストは窓の下地を消す指示を**送ってこない**（実機で確認: 背景を書いた後に
     * CREATE WINDOW と窓の中身だけを送る）。消すのは表示装置の仕事で、これをやらないと
     * **窓の中に下の画面が透ける**。実際、背景いっぱいに文字を書いた画面に窓を出すと
     * 窓の中に背景文字が残った（利用者からの報告と同じ症状）。
     *
     * 範囲は枠の矩形（行 `row`〜`row+height+1` / 桁 `col+1`〜`col+width+4`）に、
     * 枠の属性バイトが入る 1 桁（`col`）を足したもの。5250 では属性もセルを 1 つ占めるため、
     * この桁に下地の文字が残ることはない。
     *
     * **消した下地は取っておかない。** 窓を閉じるとき、ホストは
     * RESTORE SCREEN（ESC 0x12）で**画面をまるごと送り直してくる**（実機 GRIDCL7 で確認。
     * 窓を出す前に SAVE SCREEN（ESC 0x02）を送っているのはこのため）。
     * こちらで下地を持って戻すと、ホストが書き直した内容を古い下地で上書きしかねない。
     */
    private blankWindowArea;
    /**
     * DRAW/ERASE GRID LINES を適用する。
     *
     * `clearBuffer`（主構造 flag1 bit0）と各項目の `erase`（ms_flag1 bit0）で
     * 描画・消去を切り替える。消去は**同じ位置・同じ種別**の項目を取り除く
     * （ホストは引いたときと同じ指定で消しに来るため）。
     */
    applyGridLines(parsed: ParsedGridLines): void;
    /**
     * **CLEAR GRID LINES（0x61）の矩形**（1 始まり）を、それまでの罫線の穴にする（ACS `processClearGrid` は置き場の矩形だけを 0 にする。窓の穴と同じ扱い——`GuiGridLine.holes`）
     */
    clearGridRect(rect: {
        row: number;
        col: number;
        width: number;
        height: number;
    }): void;
    /** DEFINE SCROLL BAR FIELD を GUI スクロールバーとして登録 */
    addScrollBar(parsed: ParsedScrollBar, row: number, col: number): void;
    /** REM_GUI_SEL_FIELD: 選択フィールドを除去（位置一致優先、無ければ全除去） */
    removeSelectionField(row: number, col: number): void;
    /**
     * **REMOVE GUI WINDOW（0x59）**（ACS `ENPTUI5250.removeGUIWindow`）: フラグ 0x40 は引き下げの窓、0x00 は普通の窓だけを外す（ほかの値・種類の違う窓は何もしない）。
     * 外した窓の範囲（位置から幅＋6 桁・深さ＋2 行）にすっかり入っている選択欄・スクロール・バーも外す。実機の ACS のコア（DSM の WDSFBEH の W3・W4）:
     * 普通の窓に 0x40 ではカーソルの制限が残り、0x00 では外れた。~~フラグを見ずに外す~~
     */
    removeWindow(row: number, col: number, flag?: number): void;
    removeScrollBar(row: number, col: number): void;
    /**
     * CLEAR UNIT ALTERNATE: 27x132 へ切替えクリア（許可時）。
     *
     * **未許可（24x80 端末）でも罫線は残したままクリアする。** DBCS 端末（SEU 等）は
     * alternate を申告していなくてもこの命令を送ってくる（実機で確認）。S9R167D のような
     * 24x80 専用（`DSPSIZ(24 80 *DS3)`）の SFLCTL(SFLDSPCTL) 画面でも同じことが起こり、
     * 呼び出し側が「未許可なら `clearUnit()` へ倒す」実装だと、`clearUnit()` の `clearGui()` で
     * 罫線（GRDATR/GRDLIN）ごと消えてしまう——`clearUnitAlternate()` 自体を直した A の修正が、
     * 24x80 専用画面では素通しになっていた（KSN20 と同じ共有罫線レコードを使う画面での再発）。
     * 戻り値は「実際に 27x132 へ切り替わったか」を保つ（呼び出し側の警告ログ用）。
     *
     * ## 窓は閉じる（2026-08-25 に直した）
     *
     * ~~GUI 構造体は**一切**残す~~ ← **窓を残すと画面に残骸が出る。実機で再現した。**
     *
     * 元の観測（`20260728-datastream-gui-bugfixes`）で「消えては困る」と分かったのは
     * **罫線だけ**で、窓まで残す必要は一度も観測されていなかった。窓まで残していたのは
     * `closeWindowsAndSelections()` がまだ無く、`clearGui()`（罫線も消す）しか無かったため。
     *
     * 実機で確かめた（2026-08-25・`scripts/host-src/dscmd.c` の `WINCUA`）:
     * DSM に背景 → `CREATE WINDOW`(WDSF 0xD9/0x51) → `CLEAR UNIT ALTERNATE` を順に出させると、
     *
     * ```
     * 受信 04 20 00                          ← CUA
     * 受信 04 11 00 00 11 02 02 …AFTER CUA…  ← ホストは画面を作り直している
     * gui.windows = [{ row: 5, col: 10, width: 20, height: 5, title: "WN" }]  ← **残ったまま**
     * ```
     *
     * ホストは画面を消して別のものを描いているのに、こちらは 20x5 の枠と見出しを描き続ける
     * ——**画面に残骸が出る**。参照実装 2 つ（tn5250 `dbuffer.c` / tn5250j `Screen5250`）も
     * CUA で窓を閉じる。罫線は `closeWindowsAndSelections()` の対象外なので巻き添えにならない。
     */
    clearUnitAlternate(): boolean;
    addrOf(row1: number, col1: number): number;
    rowColOf(addr: number): {
        row: number;
        col: number;
    };
    /**
     * **フォーマットテーブルを消されたときに引き継ぐ、表示属性の打ち切り位置**（終端アドレス）。
     *
     * 下線・色はフィールド長で打ち切る（`docs/PROTOCOL.md` 4.3。閉じ属性を送らないアプリで
     * 非編集エリアへ漏れるのを防ぐ ACS 準拠の処置）。境界の記録は `fields` だけなので、
     * ホストが窓を重ねるとき SOH でテーブルを消すと（実機の Attn でフィールドが
     * 44 → 2 になる）**画面の中身は変わっていないのに背面の下線が伸びる**。そこで消される直前の
     * 終端をここへ引き継ぐ。
     *
     * **ホストがその行を書き直したら捨てる。** 引き継いだ境界を無条件に持ち続けると、窓が重なった行で
     * 古い境界が生き残り、**窓のタイトル帯の反転が途中で切れる**（実機の PDM ＋ Attn で 29 桁目で
     * 切れていた）。行を書き直すのは「そこのレイアウトはもう別物」という意味なので、その行の
     * 引き継ぎは無効にする。
     */
    private retainedEnds;
    private savedStack;
    /**
     * CLEAR UNIT: 既定サイズ（24x80）でクリアし、窓・選択フィールド・スクロールバーを閉じる。
     *
     * **CLEAR UNIT ALTERNATE（`clearUnitAlternate()`）とは違い、こちらは窓等を閉じる。**
     * 実機（PB1000R）のトレースで、CREATE WINDOW で出した窓を閉じて呼び出し元の
     * 画面へ戻るとき、REM_GUI_WINDOW 等の専用コマンドを送らず、素の CLEAR UNIT だけで
     * 窓を暗黙に消していることを確認した（RESTORE SCREEN で戻る実装もあるが、それとは別の経路）。
     * CLEAR UNIT ALTERNATE 側で GUI を消さないようにしたときと同じ理屈を逆向きに適用している
     * ——各コマンドが実機で実際にどう使われているかで判断するしかない。
     *
     * **罫線（GRDATR/GRDLIN）は `closeWindowsAndSelections()` の説明のとおり対象外**——
     * ここまで一括に `clearGui()` を呼んでいたのは検証していない拡大適用だった。
     */
    clearUnit(): void;
    /** 指定アドレスのセル（未書き込みは null）。SAVE SCREEN 応答の直列化で使う */
    cellAt(addr: number): InternalCell;
    /**
     * 退避して**その段の深さ**（1 起点）を返す。
     *
     * 深さを返すのは、退避の文脈を後から添える `attachSaveContext()` が
     * **どの段に添えるかを取り違えないため**。退避はコマンドごと（`wtd-applier`）に起こるのに、
     * 応答を組み立てるのはレコードを流し終えた後（`Session5250.handleRecord`）なので、
     * 1 レコードに SAVE が 2 回入ると「スタックの頂点」では先の段に添えられない
     * （`20260920-restore-screen-parity` の T4 独立点検で実測。2 段目の RESTORE で積荷が
     * 適用され、欠陥が無警告で再発した）。
     */
    saveScreen(): number;
    /**
     * **`saveScreen()` が返した段に、退避の時点のセッション層の値を添える。**
     *
     * 応答を組み立てるのはセッション層（`buildSaveScreenResponse`）なので、`saveScreen()` の時点では
     * まだ本体が無い。組み立てた直後にここへ渡し、RESTORE でホストが返してきた積荷を
     * **長さで読み飛ばす**ために使う（`20260920-restore-screen-parity` decisions D2）。
     *
     * **段は「頂点」ではなく番号で指す。** 1 レコードに SAVE が 2 回入ると、応答を組むのは
     * レコードを流し終えた後なので、頂点に添えると先の段が空のまま残る（同 work の T4 独立点検で実測）。
     * その段が既に復元されて消えていれば何もしない（呼び順に依存させない）。
     *
     * ⚠ **`depth` は位置であって同一性ではない。** 1 レコードに SAVE → RESTORE → SAVE が入ると
     * 同じ深さが別の段を指す。いまは「同じ深さへの最後の attach が勝つ」ので結果は合うが、
     * 順序に依らない形にするなら単調増加のトークンにする（`20260920-restore-screen-parity` review ラウンド 1）。
     */
    attachSaveContext(depth: number, ctx: {
        payload: Uint8Array;
        readCommand: number;
        readOutstanding: boolean;
    }): void;
    /**
     * ROLL（ESC 0x23）: `top` 行から `bottom` 行までを `lines` 行ぶん送る。
     *
     * `lines > 0` で**上へ**（画面が上にスクロールする）、負なら下へ。行番号は 1 起点。
     *
     * **空いた行は消さない——旧い内容が残る**（ACS `PS5250.processRoll` は行を写すだけ。`20260921-roll-vacated-rows`）。
     * 実機（DSM の `QsnRollUp(3,2,20)`）で、ACS のコアは空いた 18〜20 行に元の 18〜20 行を残した（下ロールでも 2〜4 行が残る）。
     * ~~下端に空行ができる~~——当 PJ は以前ここを空白にしていた。
     *
     * **不正な指定は何もしない**（ACS と同じ条件: 上端が 0・下端が画面の外・下端 ≦ 上端・行数 ＞ 下端−上端）。ACS はここで
     * センス・コードを立ててレコードの処理を打ち切り、負応答を返す——~~当 PJ は負応答をまだ返さない（台帳「DS5250 のその他の差」）ので、
     * 画面を変えないところまで合わせた~~ → 否定応答 0x1005012C と打ち切りは `wtd-applier.ts` が行う（`20260921-negative-responses`）。
     * ~~範囲を丸ごと超える送りは全消し~~。
     *
     * **フィールド定義は動かさない**——ROLL は表示イメージの移動で、
     * ホストは送った後に必要なら書き直してくる（動かすと入力欄の位置が実機とずれる）。
     * @returns 指定が正しく、処理したか
     */
    roll(top: number, bottom: number, lines: number): boolean;
    /** RESTORE SCREEN（ESC 0x12）: 直近の退避を復元 */
    restoreScreen(): RestoreResult;
    /**
     * **SOH（0x01）が申告する「欄データを送らない AID キー」の 24 ビット。**
     *
     * ホストは DDS の `CAnn`（コマンド・アテンション）で定義したキーをここへ立てて送る。
     * 立っているキーでは**打鍵した値を 1 バイトも返さない**——`CFnn`（コマンド・ファンクション）
     * との違いはこれだけで、FFW にも SF にも出てこない。
     *
     * ビットの並び（GNU tn5250 `send_data_for_aid_key`、tn5250j `dataIncluded[]` が一致）:
     * ヘッダ本体の 5〜7 バイト目が **F24〜F17 / F16〜F9 / F8〜F1**、各バイトは LSB が小さい番号。
     *
     * 実機（IBM i 7.3・`TESTLIB/KEYDSPF` の `CA03`/`CA12`/`CF06`）で採った値:
     * `SOH len=7 本体=[00 00 00 18 00 08 04]` → **F3 と F12 だけが立つ**（CF06 は立たない）。
     */
    private aidNoDataMask;
    /**
     * **SOH のフラグ 0x10（DDS の `CSRINPONLY`）: 矢印のカーソルを入力欄だけに動かす**（ACS `FFT5250.setCursorMoveToInput`・`moveCursorToInput`。`20260927-key-edit-rest`）。
     * 動かすのは画面の側（矢印の行き先を入力欄へ寄せる）。CLEAR 系・CFT・SOH で下ろし（`clearFormatTable`・`clearUnit`・`clearUnitAlternate`）、SOH で読み直す。SAVE / RESTORE で退避・復元する
     */
    private cursorInputOnly;
    /**
     * **再順序付けの先頭の欄の番号**（SOH の本体 3 バイト目。0 = 再順序付けなし。ACS `FFT5250.firstResequence`。`20260928-resequence`）。
     * READ の応答の欄の並びを、この欄から FCW 0x80nn の番号を辿る鎖にする（`readMdtFields`・`readInputFields`）。CLEAR 系・CFT・SOH で 0 に戻す（ACS `processClearFMT`）
     */
    resequenceFirst: number;
    /**
     * SOH のヘッダ本体を受け取ってマスクを更新する。**7 バイト未満なら申告なし**（0）。
     * 本体は `[フラグ, 予約, 再順序付け, エラー行, マスク×3]`。
     */
    setHeaderData(body: readonly number[] | Uint8Array): void;
    /**
     * **メッセージ行へ書き込んだらシステム・メッセージは消える。**
     *
     * ACS は WRITE ERROR CODE の本文を**メッセージ行のセルそのもの**へ書く
     * （`DS5250.processWriteErrorCode` が `SOH_msgline_num` の行を書く）ので、後続の画面が
     * その行を書き替えれば自然に消える。こちらは本文を画面に描かず `systemMessage` として
     * 別に持つ設計なので、同じ寿命になるようここで明示的に捨てる。
     *
     * これが無いと、PA0100R で PageUp が「前ページはありません。」を出したあと F12 で前画面へ
     * 戻っても、ホストがメッセージ行を消去（`EA`）しているのにメッセージが残り続ける
     * （利用者報告。ACS では残らない）。
     */
    private clearSystemMessageIfTouched;
    /**
     * **メッセージ行の行番号**（1 起点。SOH のヘッダ本体 4 バイト目。ACS `DS5250.SOH_msgline_num`）。
     *
     * 読み取り専用で公開しているのは、**退避・復元の往復を副作用なく検査できるようにするため**。
     * 以前は「システム・メッセージがどの行で消えるか」を試すプローブで間接的に測っていたが、
     * 画面を書き換えるうえ呼ぶ順に依存し、**検査が空振りしていた**
     * （`20260920-restore-screen-parity` review ラウンド 4 の must）。
     */
    get messageLineRow(): number;
    /**
     * その AID キーで**欄データを送るか**。ホストが申告していないキー（Enter・Help・
     * ロール等）と AID 0（ホスト主導の READ）は常に送る。
     *
     * `keyNumber` は F1〜F24 の番号（それ以外は `undefined`）。
     */
    sendsDataForAid(keyNumber: number | undefined): boolean;
    /**
     * CLEAR FORMAT TABLE / SOH: 入力の受け皿を消す。
     * **表示属性の打ち切り位置は `retainedEnds` へ引き継ぐ**——画面の中身は変わっていないのに
     * 下線が伸びてしまうため（`retainedEnds` のコメント参照）。
     */
    clearFormatTable(kind?: "cft" | "soh"): void;
    /**
     * **メッセージ行を最下行に戻す**（ACS `DS5250.processClearFMT` が `SOH_msgline_num` を画面の行数に戻すのと同じ。
     * CLEAR UNIT / CLEAR UNIT ALTERNATE / CLEAR FORMAT TABLE / SOH の入口で通る。`20260926-wec-msgline-row` decisions D5）。
     * 以前は 24 で固定し、戻しもしなかった——27×132 では最下行（27）ではなく 24 行に出し、前の画面の SOH の申告も残り続けた
     */
    private resetMsgLineRow;
    /**
     * その桁を含む行の引き継ぎ境界を捨てる（セル書き込みのたびに呼ぶ）。
     * ホストがその行を書き直したなら、前の画面の欄の終端はもう当てにならない。
     */
    private dropRetainedInRow;
    /**
     * 1 桁に SBCS 文字を置く。
     *
     * **任意の 2 つは役割が違う。取り違えても型は通るので注意すること**:
     * - `rawByte` — **ホストが送ってきた文字バイト**。表示（カタカナ表示モードの読み替え）と
     *   送信（画面イメージ応答・SAVE 応答）の両方で使う。ホスト発の SBCS にだけ渡す。
     * - `hostByte` — **送信にだけ使う元バイト**。受信した文字バイトではないもの
     *   （オーダー 0x1C / 0x1E の識別バイト・`UNMAPPABLE`）に渡す。`InternalCell.hostByte` の注記を参照。
     */
    setChar(addr: number, char: string, rawByte?: number, hostByte?: number): void;
    /**
     * 「このコードページでは表せない」とホストが言ってきた桁を置く。
     * `hostByte` は**送信にだけ使う元バイト**（表示には使わない。`setChar` の注記を参照）。
     *
     * **文字は空白**（1 桁を占める）。描き分けは種類（`kind`）でするので、
     * 幅の広い記号を入れて桁をずらす心配が無い——画面は `ch` 単位で桁を置いており、
     * 全角になりうる字（█ 等）を入れると以降の桁が右へずれる（実測で 1.5〜2 倍）。
     *
     * **rawByte は渡さない**（`ORDER.UNKNOWN_1C` と同じ理由）。受信した文字バイトでは
     * ないので、カタカナ表示モードが半角カナへ読み替えてしまう。
     */
    setUnmappable(addr: number, hostByte?: number): void;
    /** SO/SI 制御桁を配置（見た目は空白・1 桁占有。DBCS 桁位置維持の要） */
    setShift(addr: number, kind: "so" | "si"): void;
    /** DBCS 1 文字を lead/tail の 2 桁に配置する。
     *  lead/tail の生バイトを保持しておくと、未編集欄の送信でホスト原本の 2 バイトをそのまま戻せる
     *  （SO/SI の空/不整合を含め忠実に送るため。fieldValue の忠実パスが使う）。 */
    setDbcs(addr: number, char: string, lead?: number, tail?: number): void;
    setAttr(addr: number, byte: number): void;
    /**
     * **欄を空にする（MDT はそのまま）**（ACS `PS5250.eraseField_Work` の MDT を立てない形。WDSF 0x54 の書き込みの前）。継続欄は鎖の全区間。
     * J 欄・全角の状態の E 欄は両端の 1 桁（SO・SI）を残す（ACS の 1 桁の内側）
     */
    eraseFieldCells(field: InternalField): void;
    /** from から to まで（両端含む・線形）を null（既定空白）にする */
    eraseRange(from: number, to: number): void;
    /**
     * **継続欄の区間の順**（ACS `FFT5250.contFieldSegment`）。先頭・中間を受けた後は最終まで持ち、最終で `undefined` に戻る。
     * 欄の表を消しても戻さない（ACS も `clearFFT` で触らない）。`wtd-applier.ts` の `fieldAddFailure` が読む
     */
    continuedSegment: ContinuedPart | undefined;
    /**
     * **同じ位置の欄の FFW だけを書き換える**（ACS `FFT5250.checkNewField` の `setFFW`。長さ・FCW・E 欄の全角の状態は前のまま）。`20260927-wtd-sense-rest`
     */
    updateFieldFfw(f: InternalField, ffw: number, attrByte: number): void;
    /**
     * **ACS `FFT5250.checkNewField`**: 欄の表を入れた順に見て、`start` に始まる欄か、`start` より後ろに始まる欄（継続欄の中間・最終を除く）の
     * 最初の 1 つを返す。見つかれば ACS は新しい欄を作らない（同じ位置なら FFW だけ書き換える）
     */
    checkNewField(start: number): InternalField | undefined;
    /**
     * **1 行 1 桁の前（番地 -1）に置かれた属性**（SBA 1,0 の後の SF。ACS `PS5250.setAttributeToPlanes` の `row1col0ext` ほか）。
     * 桁を占めず、画面の先頭から効く（`snapshot` が最初の属性にする）。CLEAR UNIT で捨てる。`20260927-wtd-sense-rest`
     */
    row1col0Attr: number | undefined;
    /** 表にある欄の数（ACS は 600 欄で打ち止め） */
    fieldCount(): number;
    /** SF オーダー: フィールド定義（attrByte は startAddr-1 に書かれた属性バイト）。同じ位置・後ろの欄の扱いは呼び出し側が `checkNewField` で決める */
    addField(startAddr: number, length: number, ffw: number, attrByte: number, dbcsType?: DbcsFieldType, continued?: ContinuedPart, cursorProgression?: number, selfCheck?: SelfCheckKind, transparent?: boolean, nextResequence?: number, wordWrap?: boolean): void;
    /**
     * その番地が**純 DBCS の欄（G。FCW 0x8220）の中**か。G の欄のデータは **SO/SI 無しの 2 バイト組**で届く（実機の DDS の G 型で確かめた。
     * ホストは欄の前後を WEA 0x12 0x05 0x81／0x80 で挟む。ACS は SF の受理で欄の全桁を DBCS の対として印付ける〔`addFieldToFFT`〕ので、
     * 欄の中に置かれたバイトは組で読まれる）。`20260921-g-field-sosi`
     */
    isPureDbcsAt(addr: number): boolean;
    /** 画面順のフィールド一覧（1 始まり index はこの順） */
    orderedFields(): readonly InternalField[];
    /**
     * SOH 等でフォーマットテーブルが消える前から引き継いだフィールド終端（read-only）。
     *
     * `snapshot()` の属性打ち切りが使うのと同じ集合を、READ SCREEN / READ SCREEN EXTENDED
     * の応答（`save-screen.ts` の `fieldEndAttrAddrs`）にも渡すためのアクセサ。**生きている
     * `fields` だけを見ていると、窓を重ねる過程で SOH がフィールドを消した直後にホストが
     * READ SCREEN を要求してきたとき、消えたフィールドの終端に閉じ属性を含められない**
     * ——応答を受け取ったホストがそれをそのまま「現在の画面」として描き直すため、下線・色が
     * 本来の欄を越えて伸びたまま**ホスト側のデータとして焼き込まれてしまう**（利用者報告:
     * SEU で F4 窓を開いた状態で F1 ヘルプ窓を開くと、窓の外の背面に下線が漏れる）。
     */
    retainedFieldEnds(): ReadonlySet<number>;
    /**
     * **継続入力フィールドの区間の並び**（先頭 → 最終）を、その並びに属する任意の区間から得る。
     * 単独欄（`continued === undefined`）を渡したら自分 1 つだけを返す。
     *
     * ホストは区間を**画面順に連続して**送ってくる（5494 Functions Reference が「そう並ぶ」と
     * 決めている。GNU tn5250 `session.c` も「連続していて他の欄が混ざらない」前提で歩く）ので、
     * 画面順の前後をたどるだけで並びが決まる。
     *
     * MDT の集約（`setFieldValue`）と送信の連結（`read-response.ts`）が共通で使う。
     */
    continuedRun(field: InternalField): readonly InternalField[];
    /**
     * **既定の位置（ホーム）**: 最初の非 bypass 欄の先頭。**欄が無ければ 0（1 行 1 桁）**
     * （ACS `PS5250.setDefaultInsertCursor` → `homePos`。`20260921-cursor-per-wtd-acs`）。
     */
    homeAddr(): number;
    /**
     * **WTD の IC / MC で指された番地**（ACS `DS5250.WTD_IC_addr` / `WTD_MC_addr`。`20260921-cursor-per-wtd-acs`）。
     * **レコードをまたいで持ち越し、書式を消すときだけ捨てる**（CLEAR UNIT・CLEAR UNIT ALTERNATE・CLEAR FORMAT TABLE・
     * SOH＝ACS `processClearFMT`）。IC は MC を捨てる。どこへ置くかは WTD の終わりに決める（`wtd-applier.ts` の
     * `placeCursorAfterWtd`）。
     */
    icAddr: number | undefined;
    mcAddr: number | undefined;
    /** 書式を消したので IC / MC も捨てる（ACS `processClearFMT` の `WTD_IC_addr = -1; WTD_MC_addr = -1`） */
    private dropCursorOrders;
    fieldByIndex(index1: number): InternalField;
    /**
     * **明示の並びの値を構造どおりのセルへ置く**（`setFieldValue` から）。桁が欄を越えれば FIELD_OVERFLOW（値の長さは出さない）。
     * MDT は `setFieldValue` と同じく並びの先頭の区間に立てる
     */
    private setFieldCells;
    /**
     * **非表示の DBCS 欄の、触らない桁の目印を元の中身へ戻す**（`keepNarrow`・`keepWide`。中身をブラウザへ出さないので、編集した値には目印が載って届く）。
     * 目印が指す桁が欄の外・空きなら空白にする。非表示でない欄の値はそのまま（目印は通常の字ではないので、あとの検証が弾く）
     */
    mergeKeep(field: InternalField, value: string): string;
    fieldAt(row1: number, col1: number): InternalField;
    /**
     * フィールド値のローカル編集（spec: protected/長さは同期エラー）。
     * skipCharLengthCheck=true（DBCS フィールド）は文字数チェックを省く（呼び出し側がバイト長で検証済み）。
     */
    setFieldValue(field: InternalField, value: string, skipCharLengthCheck?: boolean, opts?: {
        eitherDbcsOn?: boolean;
    }): void;
    /** 空にした DBCS の欄の構造: 先頭に SO（`withSi` なら末尾に SI）、間は NUL（`setFieldValue`） */
    private placeEmptyShift;
    /**
     * 欄の現在値。**末尾の空白は落とす**（5250 の送信仕様）。
     *
     * `keepTrailingBlanks` は**符号付き数値欄の符号桁を見るため**にある。符号桁（最終桁）は
     * 空白か `-` で、落としてしまうと「正なのか、そもそも短いのか」が区別できない。
     * 送信変換（`read-response.ts`）だけがこれを使う。
     *
     * **未編集 DBCS 欄の経路（`dbcsRawFieldValue`）には効かない。** 符号付き数値欄が DBCS に
     * なることは無いので実害は無いが、他の用途で使うときはここを見ること。
     */
    fieldValue(field: InternalField, keepTrailingBlanks?: boolean): string;
    /** 欄が SO/SI・DBCS の構造セルを持つ（＝ホストが描いた原本のまま。setFieldValue 後は全 SBCS）。 */
    private hasDbcsStructure;
    /** 未編集 DBCS 欄をセルの生バイトから忠実に復元する（SO/SI の実位置・空・不整合をそのまま保持）。
     *  戻り値のセンチネルは read-response が生バイトで書き出す。末尾ブランクは現行同様に落とす。 */
    private dbcsRawFieldValue;
    /**
     * **未編集の DBCS 欄を桁ごとに返す**（READ の応答用。`20260927-read-dbcs-fields`）。1 桁 1 要素で、空のセル（NUL）は `undefined`。
     * ACS `DS5250.sendAll` は DBCS の欄も末尾の NUL だけを落とし、ホストが書いた実空白は送る——`fieldValue` は末尾の空白を落とすので、
     * NUL と実空白を区別できるこちらを使う。構造を持たない（編集した・SBCS だけの）欄は `undefined`。
     * **NUL だけの欄**も原本として返す（全桁 `undefined`）——構造の桁が無くても編集していない。ACS は G・O とも 0 バイトで送る（実機の READDBCS）。
     * `force` は構造を持たない欄も桁ごとに返す（継続した DBCS の欄の半角だけの区間。ACS は区間を桁のまま連結する——`20260928-cont-o-cells`）
     */
    dbcsRawCells(field: InternalField, force?: boolean): (string | undefined)[] | undefined;
    /** 欄の全桁が空のセル（NUL）か */
    private allNul;
    /** 未編集の DBCS 欄の 1 桁（センチネルは read-response が生バイトで書き出す）。空のセルは `undefined` */
    private dbcsRawCell;
    /** 末尾トリム対象の空白桁か（空セル・生バイト無しの空白・EBCDIC 空白 0x40）。構造桁は対象外。 */
    private isTrailingBlankCell;
    /** MDT の立ったフィールド（Read MDT Fields 応答用・画面順） */
    mdtFields(): readonly InternalField[];
    /**
     * **READ MDT 系で送る欄の並び**（ACS `FFT5250.firstModifiedField` / `nextModifiedField`）。再順序付けが無ければ `mdtFields()`。
     * あれば `resequenceFirst` 番の欄から FCW 0x80nn の番号を辿る: 最初の欄に MDT が無ければ次へ進み、それ以降は**辿った先が MDT でなければそこで止まる**
     * （実機の ACS のコアでも、鎖の 2 つ目に MDT が無いと 3 つ目に打っていても 1 欄だけ送った。`scripts/acs-probe/resequence.txt`）。
     * 0xFF で終わり。番号 0・範囲外・一巡も終わりにする（ACS は例外で応答を作れない——当 PJ の判断。`20260928-resequence` decisions D2）。
     * 番号は欄の表（`orderedFields()`＝番地の順）の 1 始まり。ACS の表は追加の順だが、昇順でない SF は表に入らない（`checkNewField`）ので同じ順になる（同 D3）。
     * 継続欄の MDT は並びのどこかで見る（ACS は区間ごとの `isMDTField` だが `setMDT` が並びの全区間に立てる。鎖が中間の区間を指す形は未確認）
     */
    readMdtFields(): readonly InternalField[];
    /**
     * **READ INPUT 系で送る欄の並び**（ACS `FFT5250.firstInputField` / `nextInputField`）。再順序付けが無ければ `orderedFields()`。
     * あれば同じ鎖を MDT を問わず辿る。番号 0 は表の次の欄、0xFF で終わり。範囲外・一巡は終わり
     */
    readInputFields(): readonly InternalField[];
    /** CC1 の MDT リセット等で使用 */
    resetMdt(): void;
    /** CC1: 非 bypass フィールドの MDT のみリセット */
    resetMdtNonBypass(): void;
    /**
     * CC1: 非 bypass フィールドの内容を null 化する（onlyMdt=true なら MDT の立つものだけ）。
     *
     * **ここは書き込み範囲（`WriteExtent`）に数えない。** 入力欄は画面中に散っているので、
     * 数えると矩形が全画面へ膨らみ、窓を描く WTD が CC1 を伴った場合に**本物の窓を弾いてしまう**。
     * 「数えるべき」と言える実データが無い以上、安全側（数えない）に倒す。
     * これは欄の状態リセットであって、ホストが「そこへ描いた」わけではない、という整理でもある。
     */
    nullNonBypass(onlyMdt: boolean): void;
    isFieldHidden(field: InternalField): boolean;
    snapshot(sessionId: string, keyboardLocked: boolean): ScreenSnapshot;
    /** GUI 構造体を snapshot 用に複製（存在しなければ undefined） */
    private guiSnapshot;
    /** 選択フィールドの選択状態を更新（web/MCP の選択操作で使う）。id で対象を特定 */
    setSelectionChoice(fieldId: number, choiceIndex: number, selected: boolean): boolean;
    /** 選択フィールドを id で取得（Read 応答の AID 解決用） */
    getSelectionField(fieldId: number): GuiSelectionField | undefined;
    private checkAddr;
}
export declare function nextSystemMessageSeq(): number;
export {};
//# sourceMappingURL=buffer.d.ts.map