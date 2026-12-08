import type { VtEvent } from "../protocol/parser.js";
import { VtBuffer } from "./buffer.js";
import { type VtModes } from "./modes.js";
import { type VtSnapshot, type VtStyle } from "./types.js";
/**
 * **パーサが割った命令を画面に効かせる層。**
 *
 * ここが「規格の解釈」を全部背負う——既定値・原点モード・スクロール領域・文字集合。
 * 画面そのものの操作は `VtBuffer`、`SGR` の畳み込みは `sgr.ts` に分けてあるので、
 * この層は**分岐だけ**で読める。
 *
 * ## ホストへ返す
 *
 * `DA` / `DSR` / `CPR` は**返さないとホストが待つ**（research 2.1 で `ESC[c` が実際に飛んできた）。
 * ただしここはソケットを知らないので、**返すべきバイト列を `replies` に積んで返す**だけにする。
 * 送るのはセッション層の仕事。
 */
export declare class VtTerminal {
    readonly buffer: VtBuffer;
    readonly modes: VtModes;
    style: VtStyle;
    title: string;
    /**
     * 消去・スクロール・挿入削除で**新しく現れる桁**を塗る見た目（BCE。`eraseStyleOf` の項）。
     *
     * `this.style` をそのまま渡してはいけない——下線や反転まで引き継ぐと、書いていない桁に
     * 罫が走ったり画面が反転の地色で埋まったりする。**書く（`print`）だけが `this.style`**。
     */
    private get eraseStyle();
    /** タブ位置（既定 8 桁ごと） */
    private tabs;
    /** G0/G1 の文字集合と、いま呼び出している方（`SI`/`SO`） */
    private charsets;
    private gl;
    /** `DECSC` の退避（カーソル・見た目・文字集合・原点モードをひとまとめに） */
    private savedCursor;
    /** タイトルが変わったら呼ばれる（利用側がタブ名に使う） */
    onTitle: ((title: string) => void) | undefined;
    /** ベル（`BEL`） */
    onBell: (() => void) | undefined;
    constructor(rows?: number, cols?: number, scrollbackLimit?: number);
    /** 命令を効かせ、**ホストへ返すべきバイト列**があれば返す */
    handle(events: readonly VtEvent[]): Uint8Array[];
    snapshot(): VtSnapshot;
    resize(rows: number, cols: number): void;
    private print;
    private execute;
    private esc;
    private csi;
    /** `CUP` は**原点モードでスクロール領域の上端が 1 行目になる** */
    private cup;
    private setScrollRegion;
    private setDecModes;
    private setAnsiModes;
    private deviceStatus;
    private resetTabs;
    private tabForward;
    private tabBack;
    private tabClear;
    private saveCursor;
    private restoreCursor;
    /** `DECSTR`（ソフト）: 画面は消さず、モードと見た目を既定へ */
    private softReset;
    /** `RIS`（ハード）: 画面もスクロールバックも捨てる */
    private hardReset;
    private fillScreen;
    private osc;
}
//# sourceMappingURL=terminal.d.ts.map