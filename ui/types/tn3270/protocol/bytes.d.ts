/**
 * レコードの逐次読み取り（design: 手続き型の逐次リーダ）。
 *
 * **`@ts5250/tn5250` の同名クラスの複製である**（decisions D7）。`base` へ括らない理由:
 * - 括るには tn5250 の import 書き換えが要り、この work の「5250 側は触らない」に反する
 * - 3270 側は `address.ts` と絡む読み取り（6 ビットコード表・可変長アドレス）が増える見込みで、
 *   2 つの写しが同じままとは限らない
 *
 * **括るのは「同じままだと分かってから」**。deliver 後に差分が無ければ `base` へ移す（retro で起票）。
 */
export declare class ByteReader {
    private readonly data;
    private pos;
    constructor(data: Uint8Array);
    get offset(): number;
    get remaining(): number;
    get atEnd(): boolean;
    peek(): number;
    /** 現在位置から `ahead` バイト先を読まずに覗く */
    peekAt(ahead: number): number;
    /** 現在位置から**最大** `n` バイトを読まずに取り出す（残りが少なければ短い配列。末尾で例外にしない） */
    peekUpTo(n: number): Uint8Array;
    u8(): number;
    u16(): number;
    bytes(n: number): Uint8Array;
    skip(n: number): void;
}
/** レコードの逐次書き込み */
export declare class ByteWriter {
    private buf;
    u8(b: number): this;
    u16(v: number): this;
    bytes(data: Uint8Array | readonly number[]): this;
    get length(): number;
    toUint8Array(): Uint8Array;
}
//# sourceMappingURL=bytes.d.ts.map