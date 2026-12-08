/**
 * **PCML から呼ぶ**（`POST /api/host/pcml/parse` / `/call`）。
 *
 * `host-program.ts` は**位置指定**——`args[0]`, `args[1]`…。構造体は base64 の手詰めになり、
 * 桁ずれが型で止まらない。ここは記述（`.pcml`）を読んで、**名前で**出し入れする道。
 *
 * ## 記述の出どころは IFS
 *
 * PCML はコンパイラが吐く（`CRTBNDRPG ... PGMINFO(*PCML) INFOSTMF('/…')`）。
 * jt400 にもホストへ問い合わせる経路は無い——原典の構築子を全て読んで確かめた。
 * だから読む先は IFS か、貼り付けた本文の 2 つだけ。
 */
import type { Hono } from "hono";
import { type CommandConnection, type IfsConnection } from "@ts5250/hostserver";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
import { openCommand, openIfs } from "./host-connect.js";
export interface HostPcmlDeps {
    resolver: ConfigResolver;
    /** 試験で差し替えるための口（既定は実接続） */
    connect?: (opts: Parameters<typeof openCommand>[0]) => Promise<CommandConnection>;
    connectIfs?: (opts: Parameters<typeof openIfs>[0]) => Promise<IfsConnection>;
}
export declare function registerHostPcmlRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HostPcmlDeps): void;
//# sourceMappingURL=host-pcml.d.ts.map