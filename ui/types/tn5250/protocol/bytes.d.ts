/** レコードの逐次読み取り（design: 手続き型の逐次リーダ） */
export declare class ByteReader {
    private readonly data;
    private pos;
    constructor(data: Uint8Array);
    get offset(): number;
    get remaining(): number;
    peek(): number;
    /** 現在位置から `ahead` バイト先を読まずに覗く（可変長の並びで「次の型」を見て打ち切る用途） */
    peekAt(ahead: number): number;
    /**
     * 現在位置から**最大** `n` バイトを読まずに取り出す（残りが少なければ短い配列）。
     *
     * `peekAt` と違って**末尾で例外にしない**——「決まったバイト列で始まるか」を試すのに使うため
     * （PC Organizer の標識照合）。レコード末尾に近いだけで例外になると照合できない。
     */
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
    /** 先頭 2 バイトを LL（自身を含む長さ）として埋める前提のプレースホルダ */
    toUint8Array(): Uint8Array;
}
//# sourceMappingURL=bytes.d.ts.map