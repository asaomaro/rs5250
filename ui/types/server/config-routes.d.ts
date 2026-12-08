/**
 * システム / セッション設定の CRUD API。
 *
 * 旧 `/api/profiles`（サーバー設定）と `/api/connections`（個人設定）を置き換える。
 * **保管場所の違いは経路ではなく `source` で表す**——階層（システム / セッション）と
 * 保管場所（サーバー / 個人）は直交する軸なので、URL を 4 本に割ると組み合わせが増えるだけになる。
 *
 * 信頼境界（この層が担うのは 2〜4 層目。1・5 層目はスキーマと解決点が担う）:
 *   2 層目: サーバー設定への**書き込みは admin のみ**（`canEditServer`）
 *   3 層目: 種別に合わない信頼設定を落とす（display では printer 出力、printer では pcCommand）
 *   4 層目: `autoPdfDir` と `pcCommand.allow` を保存**前**に検証する（不正な設定を永続化しない）
 */
import type { Hono } from "hono";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
export interface ConfigRouteDeps {
    resolver: ConfigResolver;
    /** サーバー設定を編集できるか（認証オフ or admin、かつファイル永続化可） */
    canEditServer: (c: {
        get: (k: "user") => AuthVars["user"];
    }) => boolean;
    /**
     * セッション設定が変わったときの後始末（`20260801-service-reconcile`）。
     *
     * **ここに実体（SessionManager / WatchRegistry）を持ち込まない**——CRUD の役目は
     * 設定を保存することで、動いているものを触るのは別の関心事。
     * 呼び先が投げない約束なので、保存の成否には影響しない。
     */
    onSessionChanged?: (ref: string, change: "saved" | "removed") => void;
}
export declare function registerConfigRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: ConfigRouteDeps): void;
//# sourceMappingURL=config-routes.d.ts.map