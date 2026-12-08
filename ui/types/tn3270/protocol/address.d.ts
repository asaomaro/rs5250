/** 12 ビット形式で表せる最大アドレス（4,096 桁）。これを超える画面は 16 ビット形式を使う */
export declare const MAX_12BIT = 4096;
/**
 * アドレス 2 バイトを復号する。
 *
 * **形式の判定は先頭バイトの上位 2 ビット**で行う:
 * - `00` → 14 ビット形式（下位 6 ビット × 2 をそのまま連結）
 * - それ以外 → 12 ビット形式（CODE 表で引く）
 *
 * 16 ビット形式は「12 ビットで表せない画面」でのみ現れるので、
 * **画面サイズを渡して呼び分ける**（`bufferSize` が 4,096 を超えるときだけ 16 ビットとみなす）。
 */
export declare function decodeAddress(hi: number, lo: number, bufferSize?: number): number;
/**
 * アドレスを 2 バイトへ符号化する。
 *
 * **こちらから送るときは 12 ビット形式を使う**（`bufferSize` が 4,096 を超えるときだけ 16 ビット）。
 * 14 ビット形式は受信側でしか現れない——ホストが使う分には読めればよく、
 * 送り分ける理由が無い（12 ビットで表せる範囲なら 12 ビットが通る）。
 */
export declare function encodeAddress(addr: number, bufferSize?: number): [number, number];
/** 通し番号 → 1 始まりの行・桁 */
export declare function toRowCol(addr: number, cols: number): {
    row: number;
    col: number;
};
/** 1 始まりの行・桁 → 通し番号 */
export declare function fromRowCol(row: number, col: number, cols: number): number;
/**
 * **欄属性バイトを「送信形式」に直す。**
 *
 * Read Buffer で属性桁を返すとき、**受け取ったバイトをそのまま返すのではない**。
 * 意味を持つ 6 ビット（`ATTR.MEANINGFUL`）だけを残し、**アドレスと同じ CODE 表**で
 * 引き直した値を送る。制御コードと衝突しない図形文字にするための決まりで、
 * アドレスの 12 ビット形式とまったく同じ理屈が属性バイトにも効いている。
 *
 * 実測: 0x00〜0xff の 256 通りすべてを SF で書き込んで s3270 に Read Buffer を撃ち、
 * 応答を数えた（`artifacts/s3270-readbuffer-attr-256.hex`）。
 * 例——`00`→`40`、`02`→`40`（0x02 は落ちる）、`f2`→`f0`、`ff`→`7d`。
 * **256 通り全部が `CODE[attr & 0x3d]` に一致した。**
 */
export declare function encodeAttribute(attr: number): number;
//# sourceMappingURL=address.d.ts.map