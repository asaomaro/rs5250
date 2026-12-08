/**
 * SQL の結果セットを保持する（画面のページング用）。
 *
 * **これはこのアプリで唯一「接続を掴み続ける」場所である。**
 * ホストサーバー接続は原則として単発完結（`20260719-hostserver-mcp-tools` D2）だが、
 * 遅延ローディングは状態なしでは成立しない——実測で、1 ページごとに接続を張り直すと
 * **150 件 3 ページで 19 秒**かかった（カーソルを保持すれば 2.4 秒）。
 *
 * MCP の `host_sql` は単発完結のまま変えていない。状態を持つのは**画面の都合**なので、
 * 画面の経路にだけ持たせる。
 *
 * 掴み続ける以上、歯止めを型と実装で持つ:
 *   - アイドル 60 秒で閉じる
 *   - 1 利用者あたり 4 つまで（超えたら**最も古いものを閉じる**）
 *   - プロセス終了時に全部閉じる
 */
import { type As400Error } from "@ts5250/base";
import { type ColumnMeta, type DbConnection, type Row } from "@ts5250/hostserver";
import { type AuthUser } from "./auth.js";
export interface ResultSet {
    id: string;
    owner: string | undefined;
    columns: ColumnMeta[];
    /** 次の行を取り出す。カーソルは開いたまま */
    rows: AsyncGenerator<Row, void, undefined>;
    /**
     * カーソルを閉じる（`openQuery` が返す冪等な `close`）。
     *
     * **`rows.return()` に頼らない。** ジェネレータは本体が開始するまで `finally` を実行しないので、
     * **1 度も反復していない結果セットは `return()` だけでは解放されない**
     * （`20260802-sql-visual-explain` の research F9 で実測）。
     * 現状は `host-sql.ts` が開いた直後に必ず 1 ページ読むので潜在的だったが、
     * 「開くだけ開いて読まない」経路が増えると顕在化する。
     */
    closeCursor?: () => Promise<void>;
    conn: DbConnection;
    /**
     * 読み終わった接続の始末。既定は閉じる。
     * プールを使う経路では**閉じずにプールへ返す**（`db-pool.ts` 参照）。
     */
    release: (conn: DbConnection) => void;
    /** 先読みして持ち越した 1 行（「続きがあるか」の判定に使う） */
    pending?: Row | undefined;
    done: boolean;
    lastUsed: number;
}
export interface PageResult {
    rows: Row[];
    hasMore: boolean;
}
export declare class ResultSetStore {
    private readonly idleMs;
    private readonly maxPerUser;
    /** テストから時刻を差し替える */
    private readonly now;
    private readonly sets;
    private seq;
    constructor(idleMs?: number, maxPerUser?: number,
    /** テストから時刻を差し替える */
    now?: () => number);
    get size(): number;
    /**
     * 結果セットを預かる。
     * **1 利用者の上限を超えたら最も古いものを閉じる**（溜め込ませない）。
     */
    open(opts: {
        owner: string | undefined;
        columns: ColumnMeta[];
        rows: AsyncGenerator<Row, void, undefined>;
        /** `openQuery` の冪等な `close`。渡すと 1 度も反復していなくても確実に解放できる */
        closeCursor?: () => Promise<void>;
        conn: DbConnection;
        release?: (conn: DbConnection) => void;
    }): ResultSet;
    /** 所有者を検査して取り出す。無ければ undefined（期限切れと区別しない） */
    get(id: string, user: AuthUser | undefined): ResultSet | undefined;
    /**
     * 次のページを取る。**1 件多く読んで持ち越す**ことで「続きがあるか」を判断する
     * （SQLCODE 100 を待つ形にすると、最後がちょうど n 件のときに余計な往復が出る）。
     */
    next(set: ResultSet, pageSize: number): Promise<PageResult>;
    /**
     * 結果セットを手放す。
     *
     * **カーソルが閉じ切ってから接続を手放す**——`rows.return()` の中で
     * closeCursor が走る（query.ts の finally）ので、それを待たずにプールへ返すと
     * 次の借り手がカーソルの閉じかけた接続を掴む。
     * 閉じ方が分からない状態（`return()` が失敗）なら**使い回さずに閉じる**。
     *
     * `hard` はプロセス終了時用。プールへ返さずその場で閉じる。
     *
     * **返る Promise は「接続を手放し終えた」ところまでを表す。**
     * 画面が再実行の前に手放しを待てるようにするため（待たないと、まだ貸し出し中の
     * 接続をプールから拾えず、再実行のたびに 4〜6 秒かかる。実測で気づいた）。
     */
    close(id: string, opts?: {
        hard?: boolean;
    }): Promise<void>;
    /** アイドルのものを閉じる */
    sweep(): void;
    /** **プロセス終了時に必ず呼ぶ**。掴んだ接続を残さない（プールへ返さずその場で閉じる） */
    closeAll(): void;
}
export type { As400Error };
//# sourceMappingURL=result-set-store.d.ts.map