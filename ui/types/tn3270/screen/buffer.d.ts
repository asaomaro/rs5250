import { type Model3270 } from "../telnet/terminal-type.js";
/**
 * 3270 の画面バッファ。**画面の真実はここ 1 箇所**。
 *
 * ## 表現（design D8）
 *
 * 桁ごとの情報を**並列 typed array**で持つ。実機のコントローラと同じ形で、
 * 走査が速く GC 圧も無い。
 *
 * ```
 * 桁:      0     1     2     3     4     5     6     7     8
 *        [attr][ A ][ B ][ C ][ SO ][日 ][日 ][ SI ][ D ]
 * ```
 *
 * **フィールド属性はバッファの 1 桁を占める**（5250 と根本的に違う）。
 * フィールドは属性桁の次から始まり、**次の属性桁の直前**で終わる。
 *
 * ## フィールドは保持しない
 *
 * `snapshot()` のたびに属性桁を走査して導出する。増分管理をやめた理由は、
 * `MF` によるフィールド属性の書き換え・`RA` による属性桁の上書き・`EW` の全消去が
 * 絡むと**組み合わせが爆発する**から。線形走査は 3,564 桁でも無視できる費用で、
 * 正しさを構造で担保できる（tn5250 の `buffer.ts` が 1,047 行に膨らんだ主因がここ）。
 *
 * ## MDT の真実も 1 箇所
 *
 * MDT は**属性桁の属性バイトのビット**に持つ（実機と同じ）。別のフラグ配列を作らない。
 */
export declare class Screen3270 {
    private readonly model;
    /** 桁ごとの EBCDIC バイト */
    private chars;
    /** 1 = その桁は属性桁 */
    private attrMark;
    /** 属性桁の基本属性バイト（属性桁以外は 0） */
    private fieldAttr;
    /** 拡張属性（SFE / SA / MF が設定）。桁ごと */
    private extColor;
    private extHilite;
    /**
     * 1 = その桁は `GE`（Graphic Escape）で置かれた＝**代替文字集合**として読む。
     *
     * 生バイトだけでは通常の EBCDIC と区別できないので、印を別に持つ。
     * 「保持は生バイト、意味は導出」の方針は保ったまま、**導出に必要な情報だけ**を足している。
     */
    private geMark;
    /** 桁ごとの文字セット属性（`XA.CHARSET` の値）。0 は基本文字集合 */
    private extCharset;
    /** 桁ごとの背景色（`XA.BACKGROUND`） */
    private extBg;
    /** 属性桁の入力制御（`XA.INPUT_CONTROL`）。1 なら混在入力を許す欄 */
    private extInputCtl;
    private cursorPos;
    private alt;
    private locked;
    rows: number;
    cols: number;
    constructor(model?: Model3270);
    get size(): number;
    get alternate(): boolean;
    get cursor(): number;
    get keyboardLocked(): boolean;
    setKeyboardLocked(v: boolean): void;
    setCursor(addr: number): void;
    /** 通し番号を画面内に丸める（3270 のバッファは**環状**——末尾の次は先頭） */
    wrap(addr: number): number;
    /**
     * サイズを切り替えて全消去する（`EW` は標準・`EWA` は代替。spec D5）。
     *
     * `EW` / `EWA` はどちらも「消してから書く」コマンドなので、内容を移す必要はない。
     */
    resize(alternate: boolean): void;
    /** 内容だけ消す（サイズは変えない） */
    clear(): void;
    /** 文字を書く。**属性桁は消える**（データが上書きしたのだから） */
    writeChar(addr: number, byte: number, charset?: number): void;
    /** `GE` で 1 文字置く（代替文字集合として読む印を付ける） */
    writeCharGe(addr: number, byte: number): void;
    /** その桁が `GE` で置かれたか */
    isGe(addr: number): boolean;
    /** 属性桁を置く（`SF` / `SFE`）。**その桁は文字を持たない** */
    startField(addr: number, attr: number): void;
    isAttrPos(addr: number): boolean;
    attrAt(addr: number): number;
    charAt(addr: number): number;
    setExt(addr: number, color: number, hilite: number): void;
    extAt(addr: number): {
        color: number;
        hilite: number;
    };
    /**
     * **文字セット属性を置く。**属性桁に置けば欄全体、文字桁に置けばその 1 桁に効く
     * （`XA.CHARSET`。`CHARSET.DBCS` なら DBCS）。
     */
    setCharset(addr: number, charset: number): void;
    charsetAt(addr: number): number;
    setBackground(addr: number, color: number): void;
    backgroundAt(addr: number): number;
    /** 属性桁に入力制御を置く（`XA.INPUT_CONTROL`。混在入力を許すか） */
    setInputControl(addr: number, on: boolean): void;
    inputControlAt(addr: number): boolean;
    /**
     * その桁を支配する属性桁の位置を返す（**手前へ環状に探す**）。
     * 属性桁が 1 つも無い＝非フォーマット画面なら `-1`。
     */
    fieldAttrPosFor(addr: number): number;
    /** 属性桁の位置を画面順に並べて返す */
    attrPositions(): number[];
    get unformatted(): boolean;
    /** その桁が保護されているか（非フォーマット画面は全体が非保護） */
    isProtectedAt(addr: number): boolean;
    /** その桁の欄の MDT を立てる／落とす */
    setMdtFor(addr: number, on: boolean): void;
    /** 全欄の MDT を落とす（WCC の resetMDT） */
    resetAllMdt(): void;
    /**
     * 非保護欄を消して MDT を落とす（`EAU` コマンド / `EUA` オーダーの土台）。
     * `from` から `to` の**手前**まで（環状）。省略時は画面全体。
     */
    eraseUnprotected(from?: number, to?: number): void;
    /** 次の非保護欄の先頭へ（`PT` オーダー） */
    /**
     * **先頭から探した最初の非保護桁。** 非保護欄が無ければ 0。
     * `EAU`（Erase All Unprotected）のカーソル位置に使う（実測）。
     */
    firstUnprotected(): number;
    nextUnprotected(from: number): number;
    /** DBCS 区間の判定に使う。その桁が SO / SI か */
    isSo(addr: number): boolean;
    isSi(addr: number): boolean;
    rowColOf(addr: number): {
        row: number;
        col: number;
    };
    /** テスト・照合用: 生バイト列をそのまま取り出す */
    rawChars(): Uint8Array;
    assertInRange(addr: number): void;
}
//# sourceMappingURL=buffer.d.ts.map