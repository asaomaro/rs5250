import { type DbConnection } from "@ts5250/hostserver";
/**
 * 接続の鍵。**パスワードも混ぜる**——混ぜないと、設定のパスワードを
 * 誤りに変えた後も待機中の接続で通ってしまう。
 * 値そのものは持たず、ハッシュだけを鍵にする（ログにも出さない）。
 *
 * ⚠ **LOB のしきい値も混ぜる。** これは接続時の属性（`setServerAttributes`）で
 * あとから変えられない。混ぜないと、しきい値 0 で張った接続を
 * 「65536 で開いたつもり」の要求に貸してしまい、**指定が黙って効かない**。
 */
export declare function poolKey(owner: string | undefined, opts: {
    host: string;
    user: string;
    password: string;
}, lobFieldThreshold?: number): string;
export declare class DbPool {
    private readonly idleMs;
    private readonly maxIdlePerKey;
    /** テストから時刻を差し替える */
    private readonly now;
    private readonly idle;
    constructor(idleMs?: number, maxIdlePerKey?: number,
    /** テストから時刻を差し替える */
    now?: () => number);
    /** 待機中の本数（貸し出し中は数えない） */
    get idleSize(): number;
    /**
     * 接続を借りる。待機中があればそれを、無ければ開く。
     * `reused` は**呼び出し側が「失敗したら 1 度だけ張り直す」判断に使う**。
     */
    acquire(key: string, open: () => Promise<DbConnection>): Promise<{
        conn: DbConnection;
        reused: boolean;
    }>;
    /** 使い終わった接続を返す。上限を超える分は閉じる */
    release(key: string, conn: DbConnection): void;
    /** **壊れているかもしれない接続を捨てる**（使い回さない） */
    discard(conn: DbConnection): void;
    /**
     * 先に 1 本開いて待たせておく（画面を開いた時点で暖める）。
     * すでに待機中があれば何もしない。
     */
    warm(key: string, open: () => Promise<DbConnection>): Promise<void>;
    sweep(): void;
    /** **プロセス終了時に必ず呼ぶ**。掴んだ接続を残さない */
    closeAll(): void;
    private closeQuietly;
}
//# sourceMappingURL=db-pool.d.ts.map