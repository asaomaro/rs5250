import type { DbConnection } from "./db-connection.js";
import { type QueryPlan } from "./plan-model.js";
export interface PlanListItem {
    /** この一覧の中での識別子（`QQUCNT`） */
    id: string;
    statement: string;
    /** 走査した表（重複なし） */
    tables: string[];
    /** 記録の件数（計画の大きさの目安） */
    recordCount: number;
}
export interface PlanListResult {
    /** 参照できたか。`false` なら `reason` に理由が入る */
    available: boolean;
    /** 参照できない理由（利用者に見せる日本語） */
    reason?: string;
    items: PlanListItem[];
}
/**
 * プランキャッシュ上位 N の一覧。
 *
 * **権限が無ければ例外にせず `available:false` と理由を返す**——
 * 一覧が使えないことは「異常」ではなく「この接続の性質」で、画面は実行履歴側へ切り替えられる。
 */
export declare function listPlansFromCache(conn: DbConnection, topN: number): Promise<PlanListResult>;
/**
 * 一覧の 1 件を計画に畳む。**同じダンプ表を `QQUCNT` で絞るだけ**（2 段目の `CALL` はしない）。
 *
 * @throws `As400Error("NOT_FOUND")` 指定の id がダンプに無いとき。
 *         **プランキャッシュは変わりうる**ので、消えたことを黙らずに伝える
 */
export declare function planFromCache(conn: DbConnection, topN: number, id: string, at: string): Promise<QueryPlan>;
//# sourceMappingURL=plan-cache.d.ts.map