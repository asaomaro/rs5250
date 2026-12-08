/**
 * SQL の実行と結果取得。
 *
 * 手順は `prepare + describe` → `open + describe` → `fetch`。
 * `executeImmediate` では**列メタデータが得られない**ため使わない
 * （原典にも「Just a plain prepare doesn't give us extended column metadata back」とある）。
 *
 * 参照: JTOpen(jtopenlite) の JDBCStatement.executeQuery /
 *       DatabaseConnection.prepareAndDescribe / openAndDescribe / fetch に対応する。
 */
import { As400Error } from "@ts5250/base";
import { DbConnection } from "./db-connection.js";
import { type ColumnMeta, type DbValue } from "./db-decode.js";
export type Row = Record<string, DbValue>;
export interface QueryResult {
    columns: ColumnMeta[];
    rows: Row[];
}
/** SQL の実行エラー。SQLCODE / SQLSTATE を**型として**公開する */
export declare class SqlError extends As400Error {
    readonly sqlCode: number;
    readonly sqlState: string;
    constructor(sqlCode: number, sqlState: string, message: string);
}
/** SELECT を実行して全行を返す */
export interface LobOptions {
    /** 1 セルあたりの取得上限。既定 64KB。**既定では取りに行かない** */
    maxBytes?: number;
}
export declare function query(conn: DbConnection, sql: string, opts?: {
    blockSize?: number;
    lob?: LobOptions;
}): Promise<QueryResult>;
/** 上限つき取得の結果 */
export interface LimitedResult extends QueryResult {
    /**
     * 上限で切ったか。**測った事実**（`limit + 1` 行目が読めたか）であって、
     * `rows.length === limit` からの推測ではない
     * ——推測にすると**上限ちょうどの結果セットで嘘になる**。
     */
    truncated: boolean;
}
/**
 * SELECT を**上限まで**取得する。上限に達したらカーソルを閉じて打ち切る。
 *
 * `query()` との違いは「**ホストから取ってくる量**」。`query()` は全件取得してから返すので、
 * 大きな表では全行がメモリに載る。実機での実測（20,000 行 × `CHAR(50)`）:
 *
 * | 取り方 | fetch 往復 | 受信バイト | 所要 |
 * |---|---|---|---|
 * | `query`（全件） | 201 | 1,191,336 | 2,072ms |
 * | `queryLimited`（上限 200） | 3 | 約 12,000 | 約 45ms |
 *
 * （3 往復目は「続きがあるか」を見る **1 行だけ**の要求）
 *
 * **途中でカーソルを閉じてもホストは健全**（同じ接続で次の SELECT も UPDATE も通る。
 * 上限 1/50/99/100/101/200/250 と 10 回連続で確認。
 * `20260730-sql-fetch-limit` research F1）。
 *
 * ⚠ `query()` にオプションを足す形にしていないのは、**渡し忘れると全件**になるため。
 * 入口を分けて「どちらの意味で読むか」を必ず選ばせる。
 */
export declare function queryLimited(conn: DbConnection, sql: string, opts: {
    limit: number;
    lob?: LobOptions;
}): Promise<LimitedResult>;
/**
 * **手続きが返した結果セット**を読む（`CALL` → `SQLCODE +466` のあと）。
 *
 * `queryLimited` と違い**文を準備しない**——準備も実行も済んでいて、
 * ホスト側にカーソルがぶら下がっている状態から始める（`execute.ts` が呼ぶ）。
 * 列定義は prepare ではなく**この open の応答**に載る（CALL は準備の時点では
 * 結果の形が決まらない。実機で実測）。
 *
 * **占有はしない。** 呼び出し側（`executeStatement`）が既に握っている区間の続きなので、
 * ここで `acquire()` すると自分自身と衝突する。
 */
export declare function readProcedureResultSet(conn: DbConnection, opts: {
    statement: string;
    cursor: string;
    limit: number;
    lob?: LobOptions;
}): Promise<LimitedResult>;
/**
 * カーソルを開いたまま「列定義」と「行のジェネレータ」を返す。
 *
 * `stream()` は列定義を返さないため、**画面のページング**のように
 * 列見出しが要る用途で使えない。`query()` は全件読んでカーソルを閉じてしまう。
 * その中間として、**呼び出し側がカーソルの寿命を握る**入口を用意する。
 *
 * ⚠ **返したジェネレータを最後まで回すか `return()` すること。**
 * 放置するとカーソルと接続が開いたままになる。
 */
export interface OpenedQuery {
    columns: ColumnMeta[];
    rows: AsyncGenerator<Row, void, undefined>;
    /**
     * カーソルを閉じて接続の占有を解く。**冪等**（何度呼んでもよい）。
     *
     * **`rows` を 1 度も回さないなら、これを呼ぶこと。** ジェネレータは本体が開始するまで
     * `finally` を実行しないため、`rows.return()` だけでは解放されない
     * （`20260802-sql-visual-explain` の research F9 で実測。以降その接続のすべての要求が
     * 「another query is in progress」になった）。
     */
    close: () => Promise<void>;
}
export declare function openQuery(conn: DbConnection, sql: string, opts?: {
    blockSize?: number;
}): Promise<OpenedQuery>;
/** SELECT を実行して 1 行ずつ返す（大きな結果セット向け） */
export declare function stream(conn: DbConnection, sql: string, opts?: {
    blockSize?: number;
}): AsyncGenerator<Row, void, undefined>;
/**
 * 行の中のロケーターを本体で置き換える。既定では呼ばれない。
 *
 * **export はテストの取っ手**（`index.ts` は公開しない）。`query()` 越しに失敗を踏ませるには
 * prepare / describe / fetch の応答を丸ごと偽装することになり、テストが失敗の再現ではなく
 * プロトコルの模写になる。`retrieveLob` が使う接続の口は `conn.request` 1 つだけなので、
 * ここを直接呼べば「request が reject する偽 conn」で足りる（spec D3）。
 */
export declare function fillLobs(conn: DbConnection, rows: readonly Record<string, DbValue>[], opts: LobOptions): Promise<void>;
//# sourceMappingURL=query.d.ts.map