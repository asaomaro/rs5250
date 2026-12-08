import type { CommandConnection, CommandResult } from "./command-connection.js";
import { type BuildOptions, type CommandValue } from "./command-build.js";
import { type CommandTemplate } from "./command-template.js";
/**
 * **テンプレートを覚えておく入れ物。**
 *
 * コマンド定義は実行中に変わらないので、同じコマンドを何度も引かない。
 * `CPYF` は 12KB あり、2 往復かかる——ループの中で毎回引くと目に見えて遅い。
 */
export declare class CommandTemplateCache {
    private readonly byKey;
    get(conn: CommandConnection, command: string, library?: string): Promise<CommandTemplate>;
    clear(): void;
    get size(): number;
}
export interface RunTemplateOptions extends BuildOptions {
    library?: string;
    cache?: CommandTemplateCache;
    /** 失敗をエラーにする（既定 true）。false なら結果を見て自分で判断する */
    throwOnFailure?: boolean;
}
/**
 * テンプレートを引き、値を埋め、実行する。
 *
 * ```ts
 * await runCommandTemplate(conn, "CRTLIB", { LIB: "TESTLIB", TEXT: "It's a test" });
 * // 実行されるのは CRTLIB LIB(TESTLIB) TEXT('It''s a test')
 * ```
 */
export declare function runCommandTemplate(conn: CommandConnection, command: string, values: Readonly<Record<string, CommandValue | undefined>>, opts?: RunTemplateOptions): Promise<CommandResult & {
    command: string;
}>;
//# sourceMappingURL=command-run.d.ts.map