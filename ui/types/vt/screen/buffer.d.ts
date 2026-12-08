import { type VtCell, type VtStyle } from "./types.js";
/**
 * **セル格子とカーソル。命令の意味は知らない**（それは `terminal.ts`）。
 *
 * ここが持つのは「書く・消す・寄せる・スクロールする」という**画面そのものの操作**だけ。
 * CSI の番号や既定値の解釈は一切入れない——入れると、規格の解釈違いを直すたびに
 * 画面の実装まで触ることになる。
 *
 * ## 遅延折返し（deferred wrap）
 *
 * DEC の端末は**右端に文字を書いた直後にはまだ折り返さない**。カーソルは右端に留まり、
 * *次の文字*が来て初めて行が変わる。これを再現しないと、右端ちょうどに書いてから
 * `CR`/`LF` が来る出力（`ls` の桁揃えで頻出）で**空行が 1 本余計に入る**。
 */
export declare class VtBuffer {
    rows: number;
    cols: number;
    private readonly scrollbackLimit;
    /** 表示中の行（`rows` 本） */
    private lines;
    /** 主画面から流れ出た行。**代替画面のぶんは入れない**（spec D7） */
    private readonly scroll;
    /**
     * これまでに履歴へ送った**延べ本数**。
     *
     * 上限に達すると `scroll.length` は変わらなくなるので、**長さだけでは増えたかどうかが
     * 分からない**（利用側が差分を送ろうとして詰まる）。累計を持てば
     * 「何本増えて、頭から何本落ちたか」が引き算で出る。
     */
    private scrollTotal;
    /** 代替画面に移る前の主画面（`undefined` なら主画面を表示中） */
    private saved;
    row: number;
    col: number;
    /** 遅延折返しの旗（右端に書いた直後） */
    private wrapPending;
    /** スクロール領域（0 起点・両端含む） */
    marginTop: number;
    marginBottom: number;
    constructor(rows: number, cols: number, scrollbackLimit?: number);
    get alternate(): boolean;
    get scrollback(): readonly VtCell[][];
    /** これまでに履歴へ送った延べ本数（上限で捨てたぶんも数える） */
    get scrollbackTotal(): number;
    get displayLines(): readonly VtCell[][];
    private blankLine;
    /**
     * カーソル位置に 1 文字置いて進める。
     *
     * `autoWrap` は `DECAWM`。無効なら右端で上書きし続ける（**行を越えない**）。
     */
    write(ch: string, style: VtStyle, autoWrap: boolean): void;
    /** 結合文字・異体字セレクタは**直前のセルに足す**（新しい桁を消費しない） */
    combine(ch: string): boolean;
    private advance;
    /**
     * 全角の**片割れを潰さない**。継続セルや全角の左を上書きするときは、対になるセルも空白に戻す。
     * これをしないと「半分だけ残った全角」が画面に居座る。
     */
    private clearHalf;
    private setCell;
    moveTo(row: number, col: number): void;
    moveBy(dRow: number, dCol: number): void;
    /** カーソルが全角の右半分に乗ったら**左に寄せる**（spec D6） */
    private snapToWideLeft;
    /** `LF` / `IND`: スクロール領域の下端なら 1 行送る */
    lineFeed(style: VtStyle): void;
    /** `RI`: 上端なら 1 行戻す */
    reverseIndex(style: VtStyle): void;
    clearWrapPending(): void;
    get pendingWrap(): boolean;
    /**
     * 領域内を上へ `n` 行。**主画面で領域が画面全体のときだけ**スクロールバックへ送る
     * （領域を切って使っているアプリの途中行を履歴に混ぜない）。
     */
    scrollUp(n: number, style: VtStyle): void;
    scrollDown(n: number, style: VtStyle): void;
    private pushScrollback;
    setMargins(top: number, bottom: number): void;
    resetMargins(): void;
    /** `EL`: 0=カーソルから右 / 1=左からカーソルまで / 2=行全体 */
    eraseInLine(mode: 0 | 1 | 2, style: VtStyle): void;
    /** `ED`: 0=カーソルから下 / 1=上からカーソルまで / 2=画面全体 / 3=スクロールバックも */
    eraseInDisplay(mode: 0 | 1 | 2 | 3, style: VtStyle): void;
    /** `ECH`: カーソル位置から `n` 桁を空白に（**桁は詰めない**） */
    eraseChars(n: number, style: VtStyle): void;
    insertChars(n: number, style: VtStyle): void;
    deleteChars(n: number, style: VtStyle): void;
    /** `IL`: **スクロール領域の中でだけ**行を押し下げる */
    insertLines(n: number, style: VtStyle): void;
    deleteLines(n: number, style: VtStyle): void;
    /**
     * 代替画面へ。**主画面とスクロールバックはそのまま取っておく**ので、
     * `vi` を抜けたら元の画面が丸ごと戻る。
     */
    enterAlternate(style: VtStyle): void;
    leaveAlternate(): void;
    /**
     * 画面の大きさを変える。
     *
     * **行の再折返しはしない**（spec の未決事項）。桁が減れば右を切り、増えれば空白で足す。
     * xterm は再折返しするが実装差が大きく、**折り返し直した結果が元と違う**方が
     * 利用者を驚かせる。まずは「切る」で始め、要望が出たら測ってから変える。
     */
    resize(rows: number, cols: number, style: VtStyle): void;
    /** `RIS` / 全消去。スクロールバックも捨てる */
    hardReset(style: VtStyle): void;
}
//# sourceMappingURL=buffer.d.ts.map