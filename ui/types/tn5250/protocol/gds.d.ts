export interface RecordHeaderFlags {
    err: boolean;
    atn: boolean;
    srq: boolean;
    trq: boolean;
    hlp: boolean;
}
export interface ParsedRecord {
    opcode: number;
    flags: RecordHeaderFlags;
    /** ヘッダを除いたデータストリーム本体 */
    data: Uint8Array;
}
/**
 * GDS レコードヘッダ（RFC 1205）を解析する。
 * LL(2) + type(2)=0x12A0 + reserved(2) + varHdrLen(1) + flags(2) + opcode(1) + data...
 */
export declare function parseRecord(record: Uint8Array): ParsedRecord;
/**
 * **クライアント発レコードのフラグ 2 バイト目**。
 *
 * ACS はクライアント → ホストの全レコードでこれを立てる（`DS5250.sendAll` / `processReadScreen` /
 * `processReadScreenEA` / `processSaveScreen` のいずれもヘッダ生成で 0x80）。
 * 以前は READ SCREEN EXTENDED(0x64) の応答と Query Reply だけに付けていた——
 * 0x64 で立てないと実機からヘルプ画面が返ってこなかったのが分かった時に、そこだけ直したため。
 * ACS に合わせて**クライアント発は全部立てる**。
 */
export declare const CLIENT_FLAG2 = 128;
/**
 * クライアント → ホストのレコードを GDS ヘッダ付きで構築する。
 * flag2 はフラグ 2 バイト目。ACS 実機はクライアント発のレコードで常に 0x80 を立てている
 * （`CLIENT_FLAG2`）。
 */
export declare function buildRecord(opcode: number, data: Uint8Array, flags?: Partial<RecordHeaderFlags>, flag2?: number): Uint8Array;
/**
 * **否定応答**（`20260921-negative-responses`）。ACS `DS5250.tokenizeData` の終わりで送る形と同じ:
 * ヘッダのフラグ 1 に ERR（0x80）、フラグ 2 は 0、オペコードは 0、データはセンス・コード 4 バイト（`00 0E 12 A0 00 00 04 80 00 00 <センス>`）
 */
export declare function buildNegativeResponse(senseCode: number): Uint8Array;
//# sourceMappingURL=gds.d.ts.map