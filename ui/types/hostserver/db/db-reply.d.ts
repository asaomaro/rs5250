import { type ColumnMeta } from "./db-decode.js";
export interface ResultFormat {
    columns: ColumnMeta[];
    /** 1 行のバイト数 */
    recordSize: number;
}
/**
 * 列定義（CP 0x3805）を解析する。
 *
 * **行内オフセットは応答に含まれない**——列の長さを順に足して求める
 * （原典も `offset_ += length` で累積している）。
 */
export declare function parseDataFormat(value: Uint8Array): ResultFormat;
export interface ResultData {
    rowCount: number;
    columnCount: number;
    /** 行ごと・列ごとの NULL 指標 */
    nulls: boolean[][];
    /** 行ごとの生バッファ */
    rows: Uint8Array[];
}
/**
 * 拡張結果データ（CP 0x380E）を解析する。
 *
 * **NULL 指標がすべて先に並び、その後に行データが続く**（行ごとに交互ではない）。
 * 指標は 1 つ `indicatorSize` バイトで、**-1 が NULL**。
 * `indicatorSize` が 0 のときは指標そのものが無い（NULL 可の列が無い場合）。
 *
 * NULL の列も行バッファ上は場所を占める（空白等で埋まる）。値の有無は指標だけで判断する。
 */
export declare function parseResultData(value: Uint8Array): ResultData;
export interface Sqlca {
    sqlCode: number;
    sqlState: string;
    updateCount: number;
}
/**
 * `SQLCODE +466`（手続きが結果セットを返した）が言う**結果セットの数**。
 *
 * SQLERRMC は「2 バイトの長さ ＋ 本体」のトークンが並ぶ。SQL0466 では
 * 手続き名・スキーマ名の 2 トークンのあとに**数が 2 バイトそのまま**置かれる
 * （実機で実測: `0014 | 0007 "RSPROC2" | 0007 "TESTLIB" | 0002`）。
 *
 * **読めなければ `undefined`。** 数を出せなくても結果セットは取れるので、
 * ここで失敗しても本題は続けられる——推測した数を出すほうが害が大きい。
 */
export declare function resultSetCountOf(value: Uint8Array): number | undefined;
/** SQLCA（CP 0x3807）。SQLCODE と SQLSTATE の位置は固定 */
export declare function parseSqlca(value: Uint8Array): Sqlca | undefined;
//# sourceMappingURL=db-reply.d.ts.map