/**
 * **プログラム呼び出し**（`POST /api/host/program`）。
 *
 * 画面を経由せずに RPG / COBOL / システム提供のプログラムを呼ぶ。
 * 下位層（`CommandConnection.call`）は既にあり、ここは**型付き引数の変換と配線**だけ。
 *
 * **数値は文字列でやり取りする**——`number` は 2^53 を超えると精度を失い、
 * 金額のような値が静かに誤る（`db/db-decimal.ts` の注記と同じ理由）。
 */
import type { Hono } from "hono";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
export interface HostProgramDeps {
    resolver: ConfigResolver;
}
export declare function registerHostProgramRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HostProgramDeps): void;
//# sourceMappingURL=host-program.d.ts.map