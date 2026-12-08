export interface CsvParseResult {
    /** 先頭行。列名として使う */
    header: string[];
    /** データ行。**ヘッダーを含まない**ので、添字 + 1 が利用者に見せる行番号になる */
    rows: string[][];
}
/**
 * 解析する。
 *
 * - 引用符の中では改行もカンマも文字として扱う。
 * - 引用符の中の `""` は `"` 1 つ。
 * - 行末は CRLF / LF / CR のいずれでもよい。
 * - **末尾の改行は行を増やさない**（`a\n` は 1 行）。
 * - **空行は読み飛ばす**（Excel の書き出しに混じるため）。ただし引用符の中の空行は残す。
 */
export declare function parseCsv(text: string): CsvParseResult;
//# sourceMappingURL=csv-parse.d.ts.map