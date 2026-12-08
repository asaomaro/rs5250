import type { LineEnding } from "./ccsid-catalog.js";
export { TEXT_CCSIDS, ccsidLabel } from "./ccsid-catalog.js";
export type { LineEnding } from "./ccsid-catalog.js";
/** 復号結果。`newline` は元のファイルで優勢だった行末 */
export interface CcsidText {
    text: string;
    newline: LineEnding;
}
/** EBCDIC 系（同梱の表で読める）か */
export declare function isEbcdicCcsid(ccsid: number): boolean;
/** この CCSID で復号できるか */
export declare function canDecodeCcsid(ccsid: number): boolean;
/**
 * この CCSID で**符号化**できるか（保存に使えるか）。
 * 復号できても符号化できない CCSID がある（Shift_JIS 系）。
 */
export declare function canEncodeCcsid(ccsid: number): boolean;
/**
 * バイト列を CCSID で復号する。
 *
 * **未対応の CCSID と、その文字コードとして成立しないバイト列は例外**（`RangeError` / `TypeError`）。
 * 黙って U+FFFD を並べると、それを編集して書き戻したときに元ファイルが壊れる。
 *
 * ただし EBCDIC は 1 バイトずつ必ず何かに対応するため「読めない」を検出できない
 * （選択が違えば化けた文字列がそのまま返る）。だから採用した CCSID を UI に見せて、
 * 利用者が選び直せるようにしている。
 */
export declare function decodeCcsidText(ccsid: number, bytes: Uint8Array): CcsidText;
/**
 * 文字列を CCSID で符号化する。`substituted` はマップ不能で SUB に落とした文字数。
 *
 * `newline: "nel"` なら `\n` を U+0085（EBCDIC 0x15）に戻してから符号化する
 * ——読んだファイルの行末の流儀を保つため。EBCDIC 以外では無視する。
 */
export declare function encodeCcsidText(ccsid: number, text: string, opts?: {
    newline?: LineEnding;
}): {
    bytes: Uint8Array;
    substituted: number;
};
//# sourceMappingURL=ccsid-text.d.ts.map