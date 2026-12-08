import type { Hono } from "hono";
import { type AuthContext, type AuthVars } from "./auth.js";
import type { SessionManager } from "./session-manager.js";
import type { AuditBuffer } from "./audit.js";
/**
 * 管理者向けの API。ユーザー管理・全セッション管理・ログ取得。すべて requireAdmin ガードの下。
 *
 * **ユーザー管理は認証時のみ**登録する（認証オフではユーザーが 1 人も存在せず意味がないため）。
 * セッション管理とログは個人利用（認証オフ＝実質管理者）でも使えるようにする——掴んだままの
 * セッションを片付けられないと困るため。
 */
export interface AdminDeps {
    /** 認証コンテキスト。未指定＝認証オフ（ユーザー管理は登録しない） */
    auth?: AuthContext;
    sessions: SessionManager;
    audit: AuditBuffer;
}
export declare function registerAdminRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: AdminDeps): void;
//# sourceMappingURL=admin.d.ts.map