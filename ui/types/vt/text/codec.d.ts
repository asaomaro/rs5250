/**
 * **VT の世界の文字符号化。**
 *
 * 5250 / 3270 は EBCDIC だが、VT は ASCII の系譜——UTF-8 が既定で、日本語のホストでは
 * Shift_JIS / EUC-JP が現役である（IBM i の PASE や AIX のロケール）。
 *
 * ## 表を 1 バイトも持たない（spec D8）
 *
 * 実測（Node のフル ICU / ブラウザ）:
 *
 * | | `TextDecoder` | `TextEncoder` |
 * |---|---|---|
 * | utf-8 | OK | OK |
 * | shift_jis / euc-jp / iso-2022-jp | **OK** | **不可**（UTF-8 専用） |
 *
 * **復号は標準に任せられる。符号化だけが自前**になるが、変換表を同梱する必要は無い——
 * **`TextDecoder` に総当たりを通して逆引き表を実行時に組み立てる**。
 * `@ts5250/ebcdic` が変換表 18,900 行を抱えている轍を踏まない（AGENTS.md「バンドルサイズ」）。
 */
export type VtEncoding = "utf-8" | "shift_jis" | "euc-jp" | "iso-2022-jp";
export declare const VT_ENCODINGS: readonly VtEncoding[];
export declare function isVtEncoding(v: string): v is VtEncoding;
/**
 * 届いたバイト列を文字へ。**多バイト文字が TCP のセグメント境界で割れても繋ぐ**ので、
 * 1 本の接続につき 1 つ作って使い回す。
 *
 * 不正なバイト列は `U+FFFD` に落ちる（**例外にしない**——端末は壊れた出力でも動き続ける）。
 */
export declare class VtDecoder {
    readonly encoding: VtEncoding;
    private readonly dec;
    constructor(encoding?: VtEncoding);
    /** 続きが来る前提で復号する（末尾の中途半端なバイトは次回へ持ち越す） */
    decode(bytes: Uint8Array): string;
    /** 接続を閉じるときに、持ち越したバイトを吐き出す */
    flush(): string;
}
export interface EncodeResult {
    bytes: Uint8Array;
    /** その符号化で表せず落とした文字（重複なし）。**黙って消さないための報告** */
    dropped: string[];
}
/**
 * 文字をホストへ送るバイト列へ。
 *
 * 表せない文字は `?`（0x3F）に落とし、**何を落としたかを返す**。
 * 打鍵のたびに例外を投げると端末として使えないため、**落として報告する**方を採る。
 *
 * `iso-2022-jp` は**符号化に対応しない**（状態を持つ符号化で、打鍵の送出には向かない。
 * 受信だけ `VtDecoder` で扱える）。
 */
export declare function encodeText(text: string, encoding?: VtEncoding): EncodeResult;
/** 逆引き表に載っている文字数（試験・診断用） */
export declare function reverseTableSize(encoding: Exclude<VtEncoding, "utf-8" | "iso-2022-jp">): number;
//# sourceMappingURL=codec.d.ts.map