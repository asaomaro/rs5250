import { type VtEncoding } from "../text/codec.js";
/**
 * **DEC ANSI エスケープ列の状態機械。**
 *
 * 構成は Paul Williams が VT500 系の実装から起こした状態図
 * （`ground` / `escape` / `csi_*` / `osc_string` / `dcs_*` / `sos_pm_apc_string`）に従う。
 * **画面のことは何も知らない**——バイト列を「命令」に割るだけ。実行は `screen/terminal.ts`。
 *
 * ## 守っていること
 *
 * - **バイト単位で回し、状態はインスタンスに持つ。** `feed()` は何度呼ばれてもよく、
 *   エスケープ列が TCP のセグメント境界で割れても壊れない（実測で必ず割れる）
 * - **不正な列は捨てて次へ進む**（`csi_ignore`）。例外を投げて端末を止めない
 * - **8 ビット C1（0x80-0x9F）は既定で採らない。** UTF-8 の後続バイトとも
 *   Shift_JIS の先頭バイトとも衝突するため、`eightBitControls` で明示的に開けたときだけ扱う
 * - **印字はまとめて出す。** 1 文字ずつイベントにすると、1 画面ぶんで数千回になる
 */
/** CSI のパラメータ。`38:2::r:g:b` のようにコロンで割れた組は配列になる */
export type VtParam = number | undefined | readonly (number | undefined)[];
export type VtEvent =
/** 画面に出す文字（復号済み。複数文字がまとまって来る） */
{
    kind: "print";
    text: string;
}
/** C0 制御（`0x00`-`0x1F` と `0x7F`）。`\r` `\n` `\b` `\t` など */
 | {
    kind: "execute";
    code: number;
}
/** `ESC` ＋ 中間バイト ＋ 終端（`ESC 7` / `ESC ( B` / `ESC =` …） */
 | {
    kind: "esc";
    intermediates: string;
    final: string;
}
/** `CSI` ＋ プレフィクス（`?` `>` `<` `=`）＋ パラメータ ＋ 中間 ＋ 終端 */
 | {
    kind: "csi";
    prefix: string;
    params: readonly VtParam[];
    intermediates: string;
    final: string;
}
/** `OSC <番号> ; <本文> ST`（タイトル設定など） */
 | {
    kind: "osc";
    command: number;
    data: string;
}
/** `DCS`（本文つき）。今は中身を使わないが、**読み飛ばした事実**は上に伝える */
 | {
    kind: "dcs";
    params: readonly VtParam[];
    intermediates: string;
    final: string;
    data: string;
};
export interface VtParserOptions {
    /** 受信の符号化（既定 `utf-8`） */
    encoding?: VtEncoding;
    /**
     * 8 ビット C1（0x80-0x9F）を制御として扱うか。**既定 false。**
     * UTF-8 / Shift_JIS の多バイト文字と衝突するので、8 ビット端末と分かっているときだけ true。
     */
    eightBitControls?: boolean;
    /** OSC / DCS の本文の上限（暴走したホストでメモリを食い潰さない）。既定 8,192 */
    maxStringLength?: number;
}
export declare class VtParser {
    private state;
    private readonly decoder;
    private readonly eightBit;
    private readonly maxString;
    /** 印字待ちのバイト（**復号は出すときにまとめて**行う。分割到着に強い） */
    private printBuf;
    private params;
    private intermediates;
    private prefix;
    private stringBuf;
    private stringOverflow;
    private dcsFinal;
    private pendingEscInString;
    constructor(opts?: VtParserOptions);
    /**
     * バイト列を食わせ、切り出せた命令を返す。
     * **返ってこなかったぶんは内部に残る**（次の `feed` で続きが来る前提）。
     */
    feed(bytes: Uint8Array): VtEvent[];
    /** 接続を閉じるときに、持ち越した文字を吐き出す */
    end(): VtEvent[];
    private flushPrint;
    /** C0 / 8 ビット C1 は**どの状態からでも割り込む**（状態図の「anywhere」） */
    private anywhere;
    private step;
    private ground;
    private escape;
    private csi;
    private dcs;
    /** OSC / DCS / SOS-PM-APC の本文を集める。終端は `ST`（`ESC \`）か `BEL` */
    private stringByte;
    private stringEnd;
    private enterEscape;
    private enterCsi;
    private enterOsc;
    private enterDcs;
    private reset;
}
/**
 * `1;2` → `[1, 2]`、`;5` → `[undefined, 5]`、`38:2::1:2:3` → `[[38,2,undefined,1,2,3]]`。
 *
 * **空は `undefined`** にする（`0` と区別が要る——既定値が命令ごとに違うので、
 * 「省略された」ことを実行側へそのまま伝える）。
 */
export declare function parseParams(text: string): VtParam[];
//# sourceMappingURL=parser.d.ts.map