/**
 * Unicode → CP932（Shift-JIS）の符号化。
 *
 * ## なぜ CP932 で返すのか
 *
 * HLLAPI 資産は **1 セル = 1 バイト**を前提に `24×80 = 1920` バイトの器を確保する。
 * CP932 なら**全角がちょうど 2 バイト**で、5250 の画面上でも全角は 2 桁（`dbcs-lead` ＋
 * `dbcs-tail` の 2 セル）を占めるので、**バイト位置と PS 位置が一致する**。
 *
 * UTF-8 だと日本語 1 文字が 3 バイトになり、1920 バイトの器に日本語画面が収まらない
 * （`20260803-hllapi-bridge` の実機検証で踏んだ）。
 *
 * ## 依存を足さない
 *
 * Node には Shift-JIS の**符号化器**が無い（`TextDecoder` は復号だけ）。
 * そこで **復号器から逆引き表を組む**——CP932 として妥当な 2 バイト列を総当たりで復号し、
 * 得られた文字から元のバイト列への対応を作る。表は起動時に 1 度だけ作る。
 *
 * この作り方なら、変換表を自前で抱え込まずに済み（保守の的が減る）、
 * **その環境の `TextDecoder` と必ず一致する**（片方だけずれる事故が起きない）。
 */
/** その文字は CP932 で表せるか */
export declare function encodable(ch: string): boolean;
/**
 * 文字列を CP932 のバイト列にする。
 *
 * **表せない文字は `?`（1 バイト）に落とす。** 落としたことは `substituted` で返す
 * ——黙って化けさせない（呼び出し側が警告に使える）。
 */
export declare function encodeCp932(text: string): {
    bytes: Uint8Array;
    substituted: number;
};
/**
 * CP932 のバイト列を文字列に戻す（HLLAPI から**入力**として渡された文字列用）。
 *
 * 呼び出し側は CP932 で書いてくるので、こちらで戻してから欄へ入れる。
 */
export declare function decodeCp932(bytes: Uint8Array): string;
/**
 * 画面 1 行ぶんの文字列を、**セル数と同じバイト数**に整える。
 *
 * 5250 の画面では全角が 2 桁を占め、CP932 でも 2 バイトなので普通は一致する。
 * ただし **CP932 に無い文字**（`?` 1 バイトに落ちる）や、
 * **DBCS の追従セル**の扱いで 1 バイトずれることがある。
 *
 * **ずれたら黙って直さない**——足りなければ空白で埋め、余ればそこで切る。
 * どちらの場合も何が起きたかを返す。
 */
export declare function fitToCells(text: string, cells: number): {
    bytes: Uint8Array;
    adjusted: number;
};
//# sourceMappingURL=hllapi-cp932.d.ts.map