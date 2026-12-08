export interface ExtColumn {
    name: string;
    /** SQL の型コード（NULL 可を示す +1 を含む生の値） */
    sqlType: number;
    length: number;
    scale: number;
    precision: number;
    ccsid: number;
    /** レコードバッファ内の開始位置 */
    offset: number;
    /** **0 以外なら LOB**。ロケーターのハンドル */
    lobLocator: number;
    lobMaxSize: number;
}
export interface ExtResultFormat {
    columns: ExtColumn[];
    recordSize: number;
}
/**
 * 超拡張列定義（CP `0x3812`）を解析する。
 *
 * **列のバッファ内オフセットは形式に含まれない**ので、長さを積み上げて求める
 * （元形式も同じ考え方）。
 */
export declare function parseSuperExtendedDataFormat(value: Uint8Array): ExtResultFormat;
export interface ExtResultData {
    /** 行ごとの生バイト列 */
    rows: Uint8Array[];
    /** 行ごとの NULL 指標（列順） */
    nulls: boolean[][];
}
/**
 * 拡張結果データ（CP `0x380E`）を解析する。
 *
 * 固定部 20 バイトのあと、行ごとに「NULL 指標（列数 × 指標サイズ）＋行データ」が並ぶ。
 */
export declare function parseExtendedResultData(value: Uint8Array): ExtResultData;
//# sourceMappingURL=db-reply-ext.d.ts.map