import type { PureDbcsTable } from "./table-types.js";
import type { Codec } from "./codec.js";
/**
 * CCSID 16684。
 *
 * **新たに表を持たない**——CCSID 1399 は「SBCS 5123 ＋ DBCS 16684」という構成であり、
 * 既存 `ibm1399-dbcs.ts` が 16684 そのもの。ICU の ibm-16684_P110-2003.ucm と
 * 突き合わせて一致を確認済み（0x4260→U+2212 / 0x43A1→U+301C / subchar 0xFEFE ほか）。
 */
export declare const ibm16684: PureDbcsTable;
/** CCSID 300。16684 に差分を当てたもの（上記参照） */
export declare const ibm300: PureDbcsTable;
/** 純 DBCS の変換（2 バイト固定） */
export declare class PureDbcsCodec implements Codec {
    readonly table: PureDbcsTable;
    readonly isDbcs = true;
    constructor(table: PureDbcsTable);
    get ccsid(): number;
    /**
     * 純 DBCS に 1 バイト文字は存在しない。
     * Codec インターフェースを満たすために置換文字を返す。
     */
    decodeByte(): number;
    decodeDbcsPair(b1: number, b2: number): number;
    encodeDbcsChar(cp: number): number | undefined;
    /**
     * 2 バイトずつ 1 文字に畳む。SO/SI は解釈しない（純 DBCS には現れない）。
     * 末尾に 1 バイト余った場合は切り捨てる（不正なバイト列で例外にしない）。
     */
    decode(bytes: Uint8Array): string;
    /** 文字列 → 2 バイト固定。マップ不能は SUB（0xFEFE 等）に置換し substituted に計上する */
    encode(text: string): {
        bytes: Uint8Array;
        substituted: number;
    };
}
/**
 * GRAPHIC / VARGRAPHIC 列の CCSID からコーデックを得る。
 *
 * UTF-16 の CCSID（1200 / 13488）はここでは扱わない——EBCDIC ではないため
 * 呼び出し側で直接デコードする。
 */
export declare function pureDbcsCodecForCcsid(ccsid: number): PureDbcsCodec;
/** 対応している純 DBCS の CCSID か */
export declare function isPureDbcsCcsid(ccsid: number): boolean;
//# sourceMappingURL=pure-dbcs.d.ts.map