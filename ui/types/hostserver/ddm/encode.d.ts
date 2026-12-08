/**
 * 数値を「符号」と「位取りを適用した数字列」に分解する。
 *
 * **文字列として扱う**——`number` の丸めで下位桁を失わないため
 * （DECIMAL(31,0) のような桁数は double で表せない）。
 */
export declare function toDigits(value: number | bigint | string, precision: number, scale: number): {
    negative: boolean;
    digits: string;
};
/**
 * パック 10 進（DECIMAL）。1 バイトに 2 桁、最終ニブルが符号。
 * 全体のバイト数は `floor(precision / 2) + 1`。
 */
export declare function encodePacked(value: number | bigint | string, precision: number, scale: number): Uint8Array;
/**
 * ゾーン 10 進（NUMERIC）。1 バイトに 1 桁（EBCDIC の数字）。
 * 負数は**最終バイトの上位ニブルを 0xD** にする。
 */
export declare function encodeZoned(value: number | bigint | string, precision: number, scale: number): Uint8Array;
/** 2 / 4 / 8 バイトの符号付き整数（ビッグエンディアン） */
export declare function encodeInt(value: number | bigint | string, bytes: 2 | 4 | 8): Uint8Array;
/**
 * 固定長の文字フィールド。**右を EBCDIC の空白（0x40）で詰める**。
 *
 * 長さを超える文字列は**切らずに拒否する**——黙って切ると、
 * 書き込んだ側は欠けたことに気づけない。
 *
 * **変換できない文字も拒否する**。コーデックは変換不能な文字を置換文字（SUB）にして
 * `substituted` で件数を返すが、これを見ずに書くと**壊れた値が静かに保存される**
 * （実機検証で、CCSID 37 のコーデックに日本語を渡して `` が 3 つ書き込まれた）。
 * DBCS を書きたい場合は DBCS 対応の CCSID のコーデックを渡すこと。
 */
export declare function encodeChar(value: string, length: number, encoder: (text: string) => {
    bytes: Uint8Array;
    substituted: number;
}): Uint8Array;
//# sourceMappingURL=encode.d.ts.map