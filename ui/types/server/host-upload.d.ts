/**
 * CSV 取り込みの API（database サーバー経由の INSERT）。
 *
 * ⚠ **このルートは IBM i に書き込む。** 以前は「ホスト API のうち書き込むのはここだけ」
 * だったが、2026-07-30 に `/api/host/sql` も非クエリ文（DML / DDL）を実行するようになった
 * （`host-sql.ts` の冒頭。認可の考え方はこちらと同じ結論を踏襲している。design DD6）。
 *
 * 認可は他のホスト API と同じく「接続を持つユーザーなら誰でも」。
 * **書ける範囲は IBM i 側のオブジェクト権限が決める**——アプリ側で追加の制限を掛けると、
 * ホストで許された操作を UI が勝手に禁じることになり、既存の設計思想と食い違う。
 *
 * ⚠ **コミットメント制御を使っていない。** 途中のバッチで失敗しても書けた分は残る。
 * よって「何行目まで確定したか」を返すことが仕様上の要求になっている。
 * （経路は DDM から SQL の INSERT に移した。DDM は本家 ACS が使っておらず、
 *   DBCS の表を開けない等の制約があった。`20260720-sql-insert-upload` の research 参照）
 */
import { Hono } from "hono";
import { type UploadRejection } from "@ts5250/hostserver";
import { type ConnectOptions } from "@ts5250/tn5250";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
export interface HostUploadDeps {
    resolver: ConfigResolver;
}
export interface UploadArgs {
    opts: ConnectOptions;
    library: string;
    file: string;
    header: readonly string[];
    rows: readonly (readonly (string | null)[])[];
    emptyAsNull?: boolean;
}
export type UploadOutcome = {
    ok: true;
    committedRows: number;
    uncertainRange?: {
        from: number;
        to: number;
    };
    /** 途中で失敗した理由。**巻き戻せない書き込みでは最も重要な情報**なので必ず返す */
    error?: string;
    batchSize: number;
    ms: number;
} | {
    ok: false;
    rejections: UploadRejection[];
    truncated: boolean;
};
/**
 * 取り込みの**唯一の実行経路**。HTTP ルートも MCP ツールもここを通す。
 * 入口ごとに検査や順序が分岐すると、片方だけ緩い経路ができる（design）。
 *
 * 順番だけを持ち、判断は core の純関数（`prepareUpload`）に委ねる。
 */
export declare function uploadRows(args: UploadArgs): Promise<UploadOutcome>;
/** CSV 文字列から取り込む（MCP の受け口。解析は core の同じ実装を使う） */
export declare function uploadCsv(args: Omit<UploadArgs, "header" | "rows"> & {
    csv: string;
}): Promise<UploadOutcome>;
export declare function registerHostUploadRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HostUploadDeps): void;
//# sourceMappingURL=host-upload.d.ts.map