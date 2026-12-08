/**
 * **CL コマンドのプロンプト**（`POST /api/host/command/template` と `/run`）。
 *
 * IBM i の F4 に当たるもの——コマンドの定義を引き、パラメータを並べ、埋めて実行する。
 *
 * **組み立てと検証はここ（サーバー）でやる**。引用の規則は `@ts5250/hostserver` の
 * `buildCommand` にしかない。ブラウザ側に写すと二重管理になり、**片方だけ直る**。
 * UI は値の入れ物に徹する。
 */
import type { Hono } from "hono";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
export interface HostCommandDeps {
    resolver: ConfigResolver;
}
export declare function registerHostCommandRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HostCommandDeps): void;
//# sourceMappingURL=host-command.d.ts.map