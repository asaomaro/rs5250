/**
 * 表への行追加（パラメータマーカー付き INSERT）。
 *
 * **`prepareAndDescribe` → `changeDescriptor` → `execute` の 3 段は
 * 分けられない 1 つの操作**である。間に別の SQL を流すと、同じ RPB に別の文が
 * 準備されてこちらの文が失われ、`Prepared statement not found` になる
 * （スパイクで実際に踏んだ）。よって 3 段をこの関数の中で完結させ、
 * 呼び出し側が割り込める形の API を公開しない。
 *
 * ⚠ この関数を呼んでいる間、その接続に他の SQL を流してはならない。
 *
 * ⚠ **コミットメント制御は使わない**。途中のバッチで失敗しても、
 * それまでに書いた行は残る。何行目まで確定したかは応答から特定できないため、
 * 「確定した行数」と「確定不明な範囲」を分けて返す。
 *
 * 参照: jtopenlite `JDBCPreparedStatement`（コンストラクタの prepareAndDescribe →
 * changeDescriptor）と `JDBCStatement.execute`。逐語移植ではない。
 */
import { As400Error } from "@ts5250/base";
import type { DbConnection } from "./db-connection.js";
import { type MarkerFormat } from "./marker-format.js";
/**
 * 1 バッチのマーカーデータの上限（バイト）。
 *
 * **実機（PUB400）で測って妥当性を確認した値**である。
 * `(ID INTEGER, S CHAR(50))` の表（1 行 58 バイト）で 1MB = 18,078 行/バッチ となり、
 * そこまで一度も失敗しなかった:
 *
 * | 行数 | 所要 | 往復 |
 * |---|---|---|
 * | 10,000 | 3.1 秒 | **1** |
 * | 20,000 | 5.0 秒 | 2 |
 *
 * server 側の受理上限が 10,000 行なので、**現実の 1 回の取り込みは必ず 1 往復に収まる**。
 * サーバー側の限界には当たらなかったが、これ以上広げてもメモリを掴むだけで得が無いため
 * ここで止める。
 */
export declare const DEFAULT_MAX_BATCH_BYTES: number;
export interface InsertResult {
    /** 書き込みが確定した行数（確実に書けた下限） */
    committedRows: number;
    /**
     * 失敗したバッチの行範囲（1 始まり）。この範囲は**書けたか書けなかったか不明**。
     * 成功時は付かない。
     */
    uncertainRange?: {
        from: number;
        to: number;
    };
    /** 失敗の理由（`uncertainRange` があるときのみ） */
    error?: string;
    /** 1 バッチに詰めた行数 */
    batchSize: number;
}
/** 値を詰められなかった行の情報。呼び出し側が行番号つきで報告できるようにする */
export declare class InsertEncodeError extends As400Error {
    /** CSV のデータ行番号（1 始まり） */
    readonly row: number;
    readonly columnIndex: number;
    constructor(
    /** CSV のデータ行番号（1 始まり） */
    row: number, columnIndex: number, message: string, code: "UNSUPPORTED_TYPE" | "CONFIG_ERROR");
}
export interface InsertRowsArgs {
    library: string;
    table: string;
    /** 挿入する列名。**表の実列名**を渡すこと（CSV のヘッダーをそのまま渡さない） */
    columns: readonly string[];
    /** 値。列数ぶんの文字列 or null */
    rows: readonly (readonly (string | null)[])[];
    maxBatchBytes?: number;
}
export declare function insertRows(conn: DbConnection, args: InsertRowsArgs): Promise<InsertResult>;
/** 上限バイト数に収まる行数。**最低 1 行は送る**（0 だと進まなくなる） */
export declare function batchSizeFor(format: MarkerFormat, maxBytes: number): number;
//# sourceMappingURL=insert.d.ts.map