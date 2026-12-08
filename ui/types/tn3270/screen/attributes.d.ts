import type { ScreenColor } from "./types.js";
/**
 * 基本フィールド属性バイトと拡張属性の解釈。
 *
 * **ビットの意味はすべて実測で確定した**（`artifacts/attr.trc` / `color2.trc`）。
 * 詳細と根拠は `protocol/constants.ts` のコメントを参照。
 */
export interface FieldAttr {
    protected: boolean;
    numeric: boolean;
    /** 保護＋数字。カーソルが飛ばす欄（実測で `protected,skip` と復号された） */
    autoSkip: boolean;
    intensified: boolean;
    /** 非表示（パスワード等） */
    hidden: boolean;
    detectable: boolean;
    modified: boolean;
}
/**
 * 基本属性バイトを解く。
 *
 * **0x02 / 0x40 / 0x80 は意味を持たない**——バイトを EBCDIC の図形文字にするための埋めで、
 * 実測でも `0x40` `0x80` 単独は `default` と復号された。
 * だから `0xE0` と `0x20` は同じ「保護」を表す。
 */
export declare function parseFieldAttr(byte: number): FieldAttr;
/** MDT のビットだけを立てた／落とした属性バイトを返す */
export declare function withMdt(byte: number, on: boolean): number;
/** 拡張属性の前景色コード → 表示色 */
export declare function colorOf(code: number): ScreenColor;
export interface Highlight {
    blink: boolean;
    reverse: boolean;
    underline: boolean;
}
/** 拡張ハイライトのコード → 見た目 */
export declare function highlightOf(code: number): Highlight;
//# sourceMappingURL=attributes.d.ts.map