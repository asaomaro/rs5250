export interface MarkerField {
    /** SQL 型番号（例 453 = CHAR、449 = VARCHAR、497 = INTEGER） */
    sqlType: number;
    /** **マーカーデータの中でこの列が占めるバイト数**（VARCHAR なら長さ 2 バイトを含む） */
    length: number;
    /** 数値の位取り。文字列では文字数が入る */
    scale: number;
    precision: number;
    /** 文字列列の CCSID。数値列は 0 */
    ccsid: number;
    /** 行バッファ内の開始位置（length の累積） */
    offset: number;
}
export interface MarkerFormat {
    fields: MarkerField[];
    /** 1 行のバイト数。サーバーの申告値をそのまま使う */
    rowSize: number;
    /**
     * 受け取ったままのバイト列。
     * **`changeDescriptor` でそのまま送り返す**ため保持する
     * （こちらで組み立て直すと、解釈できていない欄を落としかねない）。
     */
    raw: Uint8Array;
}
/**
 * `0x3813` を解析する。
 *
 * **`rowSize` は自分で足し算せずサーバーの申告を使う**——
 * 型ごとのバイト数を推測しないという方針の要。
 * ただし累積が申告と食い違えば前提が崩れているので拒否する。
 */
export declare function parseMarkerFormat(value: Uint8Array): MarkerFormat;
//# sourceMappingURL=marker-format.d.ts.map