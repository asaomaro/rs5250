/**
 * HLLAPI ブリッジの入口（`POST /api/hllapi`）。
 *
 * **Rust の接続層はここだけを叩く。** HLLAPI の 1 呼び出しが HTTP 1 往復に対応する
 * （`spec.md` 設計方針 1）。同期 API を非同期のサーバーへ写すのに、
 * 相関も接続の使い回しも要らない形にしてある。
 *
 * 認可は他の `/api/host/*` と同じ——接続を持つ利用者なら誰でも。
 * 見える範囲は `SessionManager` が利用者で絞る。
 */
import { Hono } from "hono";
import type { AuthVars } from "./auth.js";
import type { SessionManager } from "./session-manager.js";
import { HllapiState } from "./hllapi.js";
export interface HllapiRouteDeps {
    sessions: SessionManager;
    /** 呼び出しをまたぐ状態（短縮名の対応表・論理カーソル） */
    state?: HllapiState;
}
export declare function registerHllapiRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HllapiRouteDeps): void;
//# sourceMappingURL=hllapi-routes.d.ts.map