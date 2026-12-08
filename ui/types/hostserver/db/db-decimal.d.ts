/** パック 10 進数のバイト長（桁数を奇数へ切り上げてから /2 + 1） */
export declare function packedByteLength(numDigits: number): number;
/**
 * パック 10 進数 → 文字列。1 バイトに 2 桁、最終ニブルが符号。
 *
 * @param numDigits 全体の桁数（precision）
 * @param scale 小数点以下の桁数
 */
export declare function packedDecimalToString(data: Uint8Array, offset: number, numDigits: number, scale: number): string;
/**
 * ゾーン 10 進数 → 文字列。1 バイトに 1 桁（下位ニブル）、
 * **最終バイトの上位ニブル**が符号。
 *
 * @param numDigits 全体の桁数（＝バイト長）
 * @param scale 小数点以下の桁数
 */
export declare function zonedDecimalToString(data: Uint8Array, offset: number, numDigits: number, scale: number): string;
/**
 * 文字列 → パック 10 進数。`packedDecimalToString` の逆。
 *
 * **往復で値が変わらないこと**を検査で固定してある——符号ニブルと奇数桁の詰め方は
 * 取り違えやすく、間違えても「それらしいバイト列」になるので気づきにくい。
 */
export declare function stringToPackedDecimal(text: string, numDigits: number, scale: number): Uint8Array;
/**
 * 文字列 → ゾーン 10 進数。`zonedDecimalToString` の逆。
 *
 * 1 バイト 1 桁（上位ニブルは 0xF）。**最終バイトの上位ニブルが符号**——
 * パックと位置が違うので取り違えに注意（読む向きの注記と同じ）。
 */
export declare function stringToZonedDecimal(text: string, numDigits: number, scale: number): Uint8Array;
//# sourceMappingURL=db-decimal.d.ts.map