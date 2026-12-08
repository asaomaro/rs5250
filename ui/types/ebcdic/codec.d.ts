import type { SbcsTable, StatefulTable } from "./table-types.js";
/** SO（Shift Out・DBCS モードへ）/ SI（Shift In・SBCS モードへ）制御文字 */
export declare const SO = 14;
export declare const SI = 15;
/** SBCS / DBCS 共通のコーデックインターフェース */
export interface Codec {
    readonly ccsid: number;
    readonly isDbcs: boolean;
    decodeByte(byte: number): number;
    decode(bytes: Uint8Array): string;
    encode(text: string): {
        bytes: Uint8Array;
        substituted: number;
    };
    /** DBCS 2 バイトを Unicode に（DBCS コーデックのみ。SBCS は undefined） */
    decodeDbcsPair?(b1: number, b2: number): number;
    /** Unicode を DBCS 2 バイト(b1<<8|b2)に（マップ不能は undefined） */
    encodeDbcsChar?(cp: number): number | undefined;
}
/** SBCS の EBCDIC ⇔ Unicode 変換（ピュアロジック・Node API 非依存） */
export declare class SbcsCodec implements Codec {
    readonly table: SbcsTable;
    readonly isDbcs = false;
    constructor(table: SbcsTable);
    get ccsid(): number;
    /** EBCDIC バイト 1 個 → Unicode コードポイント（未定義は U+FFFD） */
    decodeByte(byte: number): number;
    /** EBCDIC バイト列 → 文字列（未定義は U+FFFD で可視化） */
    decode(bytes: Uint8Array): string;
    /**
     * 文字列 → EBCDIC バイト列。マップ不能文字は SUB（0x3F）に置換し、置換数を返す
     * （呼び出し側で substituted > 0 を警告ログにする。spec「変換不能文字」）。
     */
    encode(text: string): {
        bytes: Uint8Array;
        substituted: number;
    };
}
/**
 * EBCDIC_STATEFUL（DBCS）の EBCDIC ⇔ Unicode 変換。
 * SO(0x0E)/SI(0x0F) でモード遷移。SBCS 部は 1 バイト、DBCS 部は 2 バイト（SO..SI で囲む）。
 */
export declare class DbcsCodec implements Codec {
    readonly table: StatefulTable;
    readonly isDbcs = true;
    constructor(table: StatefulTable);
    get ccsid(): number;
    /** SBCS モードの 1 バイトデコード（SO/SI をまたがない用途。DBCS は decode を使う） */
    decodeByte(byte: number): number;
    /** DBCS 2 バイト → Unicode */
    decodeDbcsPair(b1: number, b2: number): number;
    /** Unicode → DBCS 2 バイト(b1<<8|b2)。マップ不能は undefined */
    encodeDbcsChar(cp: number): number | undefined;
    /** SO/SI ステートマシンでバイト列を文字列にデコードする（DBCS は 1 文字に畳む） */
    decode(bytes: Uint8Array): string;
    /**
     * 文字列 → EBCDIC バイト列。SBCS 文字はそのまま、DBCS 文字は SO..SI で囲んで 2 バイトで出す。
     * 連続する DBCS 文字は 1 組の SO/SI にまとめる。マップ不能は SUB に置換し substituted に計上。
     */
    encode(text: string): {
        bytes: Uint8Array;
        substituted: number;
    };
}
/**
 * 表示コード切替（カナ⇔英小文字）の SBCS 再解釈は **`katakana.ts` に分離済み**
 * （`@ts5250/ebcdic/katakana`）。ここからの再輸出は、この入口の公開面を変えないためだけに在る。
 *
 * **ブラウザから使う側は `@ts5250/ebcdic/katakana` を直接指すこと。**
 * この `codec.js` は 5 表すべてを静的 import するので、経由すると表が丸ごと付いてくる。
 */
export { katakanaChar, latinChar } from "./katakana.js";
/** CCSID → codec。37=SBCS、930/939/1399（＋エイリアス）=DBCS */
export declare function codecForCcsid(ccsid: number): Codec;
//# sourceMappingURL=codec.d.ts.map