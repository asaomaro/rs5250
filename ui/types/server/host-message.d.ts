/**
 * **メッセージ待ち行列**（一覧・送信・応答・削除）。
 *
 * 主目的は**照会メッセージへの応答**——応答しないとジョブが止まったままになる。
 * いままで画面（`DSPMSG`）を操作するしか手が無かった。
 *
 * ## 既存の 3 層に載せる（新しい配管は無い）
 *
 * | 操作 | 層 |
 * |---|---|
 * | 一覧 | SQL（`QSYS2.MESSAGE_QUEUE_INFO`） |
 * | 送信・応答・全消し | CL（`SNDMSG` / `SNDRPY` / `CLRMSGQ`） |
 * | キー指定の削除 | **プログラム呼び出し**（`QSYS/QMHRMVM`） |
 *
 * **`RMVMSG` は使えない**——`CPD0031`「Command RMVMSG not allowed in this setting.」。
 * CL プログラム内でしか呼べない命令なので、API を直接呼ぶ（`20260804-program-call` が効いた）。
 */
import type { Hono } from "hono";
import { z } from "zod";
import { type CommandConnection } from "@ts5250/hostserver";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
export interface HostMessageDeps {
    resolver: ConfigResolver;
}
declare const sendSchema: z.ZodObject<{
    source: z.ZodObject<{
        system: z.ZodOptional<z.ZodString>;
        session: z.ZodOptional<z.ZodString>;
    }, z.core.$strict>;
    text: z.ZodString;
    toUser: z.ZodOptional<z.ZodString>;
    toQueue: z.ZodOptional<z.ZodString>;
    toLibrary: z.ZodOptional<z.ZodString>;
    inquiry: z.ZodOptional<z.ZodBoolean>;
    replyQueue: z.ZodOptional<z.ZodString>;
    replyLibrary: z.ZodOptional<z.ZodString>;
}, z.core.$strip>;
declare const replySchema: z.ZodObject<{
    source: z.ZodObject<{
        system: z.ZodOptional<z.ZodString>;
        session: z.ZodOptional<z.ZodString>;
    }, z.core.$strict>;
    queue: z.ZodString;
    library: z.ZodOptional<z.ZodString>;
    key: z.ZodString;
    reply: z.ZodString;
}, z.core.$strip>;
/**
 * 一覧の SQL を組む。
 *
 * **`SELECT *` は使えない**——`MESSAGE_KEY` が BINARY 型で DB 層が
 * `unsupported type BINARY (912)` で断る。**`HEX()` で取る**。
 *
 * **本文は VARGRAPHIC** なので `CAST(… CCSID …)` を通さないと読めない。
 */
export declare function buildListSql(opts: {
    queue: string;
    library: string;
    ccsid: number;
    max: number;
    onlyInquiry?: boolean;
}): string;
/** 送信の CL を組む（**値は必ず検査してから**通す） */
export declare function buildSendCommand(input: z.infer<typeof sendSchema>): string;
/** 応答の CL を組む。**キーは `X'…'` で渡す** */
export declare function buildReplyCommand(input: z.infer<typeof replySchema>): string;
/**
 * キー指定でメッセージを消す（`QSYS/QMHRMVM`）。
 *
 * **修飾名は 20 バイト**（名前 10 ＋ ライブラリー 10）。10 バイトだと `CPF2403`（実機で確認）。
 */
export declare function removeByKey(conn: CommandConnection, opts: {
    queue: string;
    library: string;
    keyHex: string;
    ccsid: number;
}): Promise<Awaited<ReturnType<CommandConnection["call"]>>["result"]>;
export declare function registerHostMessageRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HostMessageDeps): void;
export {};
//# sourceMappingURL=host-message.d.ts.map