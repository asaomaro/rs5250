/**
 * SQL 実行計画の API（Visual Explain 相当）。
 *
 * ## 経路は 2 つあり、**特権の要否が違う**
 *
 * | 経路 | 中身 | 特権 |
 * |---|---|---|
 * | `POST /api/host/sql/explain` | **自ジョブの DB モニター**で今の文の計画を採る | **不要** |
 * | `GET /api/host/plans` | **プランキャッシュ**の上位 N（他の利用者の文も含む） | **要** |
 *
 * どちらも `20260802-sql-visual-explain` の research で実機 2 台（実機 7.3 / PUB400 7.5）に
 * 当てて確かめた。特権なしの PUB400 で、自ジョブ採取は通り、プランキャッシュは
 * `-443/38501` で拒否された。
 *
 * ## explain は**専用のプールキー**を使う
 *
 * 採取中は `STRDBMON` がその接続のジョブ全体を見ているので、**同じ接続に通常の SQL が流れると
 * 巻き込む**。既存プールは `(利用者, 接続先)` で共有されるため、キーに `"explain"` を足して分ける。
 * 毎回新規接続にしないのは、PUB400 で接続の確立に 4〜7 秒かかるため（`db-pool.ts` の実測）。
 *
 * ## 索引の作成に専用の入口を作らない
 *
 * 助言から組み立てた `CREATE INDEX` は **`/api/host/sql` に投げる**。
 * SQL ペインに同じ文を打てば通る（`isNonQueryStatement` → `executeStatement`）ので
 * **新しい権限を増やさない**うえ、監査・エラー処理・文言を既存経路と揃えられる。
 */
import { Hono } from "hono";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
import { type DbPool } from "./db-pool.js";
export interface HostPlanDeps {
    resolver: ConfigResolver;
    /** **explain 専用のキーで借りる**（通常の SQL と混線させない） */
    pool: DbPool;
}
export declare function registerHostPlanRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HostPlanDeps): void;
//# sourceMappingURL=host-plan.d.ts.map