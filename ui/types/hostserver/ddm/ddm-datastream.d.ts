export declare const DDM_GDS_ID = 208;
/** コードポイント（原典の定数名を残す） */
export declare const DDM_CP: {
    readonly EXCSAT: 4161;
    readonly EXCSATRD: 5187;
    readonly EXTNAM: 4446;
    readonly ACCSEC: 4205;
    readonly ACCSECRD: 5292;
    readonly SECCHK: 4206;
    readonly SECCHKRD: 4633;
    readonly SECCHKCD: 4516;
    readonly SECMEC: 4514;
    readonly SECTKN: 4572;
    readonly USRID: 4512;
    readonly PASSWORD: 4513;
    readonly S38OPEN: 53265;
    readonly S38OPNFB: 54276;
    readonly S38UFCB: 53535;
    readonly S38CLOSE: 53252;
    readonly S38PUTM: 53267;
    readonly S38BUF: 54277;
    readonly S38MSGRM: 53761;
    readonly DCLNAM: 4406;
};
/** SECMEC の値。SHA=8 / DES=6（パスワードレベルで決まる） */
export declare const SECMEC_SHA = 8;
export declare const SECMEC_DES = 6;
/** バイト列を順に書き出す小さなヘルパ（可変長フレームを組み立てる） */
export declare class DdmWriter {
    private readonly parts;
    u8(v: number): this;
    u16(v: number): this;
    u32(v: number): this;
    bytes(b: Uint8Array): this;
    get length(): number;
    build(): Uint8Array;
}
/** バイト列を順に読む。**逐次読み**（周辺コードのスタイルに合わせる） */
export declare class DdmReader {
    private readonly buf;
    private pos;
    constructor(buf: Uint8Array);
    get offset(): number;
    get remaining(): number;
    private need;
    u8(what?: string): number;
    u16(what?: string): number;
    u32(what?: string): number;
    take(n: number, what?: string): Uint8Array;
    skip(n: number, what?: string): void;
}
export interface DdmHeader {
    /** フレーム全体の長さ（この 2 バイトを含む） */
    length: number;
    formatId: number;
    correlationId: number;
    chained: boolean;
}
/** 6 バイトのフレームヘッダーを読む */
export declare function readHeader(r: DdmReader, what: string): DdmHeader;
/** フレーム先頭に長さを埋めて完成させる（LL は自分自身を含む） */
export declare function frame(formatId: number, correlationId: number, body: Uint8Array): Uint8Array;
/** LL/CP つきのパラメータ（LL は自分自身を含む 4 バイト＋データ） */
export declare function param(cp: number, data?: Uint8Array): Uint8Array;
/** EBCDIC の空白（0x40）で 10 バイトに詰めた名前 */
export declare function padName10(name: string, encode: (t: string) => {
    bytes: Uint8Array;
    substituted: number;
}): Uint8Array;
/**
 * DDM のメッセージ（S38MSGRM）。ホストからのエラー／情報。
 *
 * 原典 `DDMConnection.getMessage` に対応する。ID は EBCDIC 7 バイト。
 */
export interface DdmMessage {
    id: string;
    text: string;
}
//# sourceMappingURL=ddm-datastream.d.ts.map