/**
 * ホストサーバー経由の HTTP API に共通する部品。
 *
 * `host-lists.ts` に閉じていたものを、SQL API（`host-sql.ts`）が 3 箇所目の利用者になった時点で
 * 切り出した。**同じ形を 3 度書かない**——とくに `sourceSchema` と `statusOf` は、
 * ずれると「接続先の指定方法が API ごとに違う」「同じ失敗が別のステータスで返る」ことになる。
 */
import { z } from "zod";
import { As400Error } from "@ts5250/base";
import { type ConnectOptions } from "@ts5250/tn5250";
import type { AuthUser } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
/**
 * 取得元の指定。**システムだけで足りる**——ホストサーバーは装置名も画面サイズも使わないため。
 * セッション設定を指定してもよい（親システムに解決される）が、必須ではない。
 */
export declare const sourceSchema: z.ZodObject<{
    system: z.ZodOptional<z.ZodString>;
    session: z.ZodOptional<z.ZodString>;
}, z.core.$strict>;
export type SourceInput = z.infer<typeof sourceSchema>;
/**
 * エラーを HTTP ステータスへ写す。
 *
 * **502 は「上流（IBM i）との通信に失敗した」意味に限る。**
 * 設定の誤りや認可の失敗まで 502 にすると、呼び出し側が
 * 「ホストが落ちている」のか「指定が間違っている」のかを区別できない。
 */
export declare function statusOf(e: As400Error): 400 | 403 | 404 | 409 | 502;
/**
 * 未指定（undefined）の項目を落とす。
 * `exactOptionalPropertyTypes` のため、`{ user: undefined }` は
 * 「指定していない」ではなく「undefined を指定した」になってしまう。
 */
export declare function compact<T extends object>(value: T | undefined): {
    [K in keyof T]-?: Exclude<T[K], undefined>;
};
/** 接続設定から資格情報を解く。**ブラウザへは渡さない**（解決結果はサーバー内に留める） */
export declare function resolveSource(resolver: ConfigResolver, source: SourceInput, user: AuthUser | undefined): ConnectOptions;
//# sourceMappingURL=host-api.d.ts.map