import type { CoreLogger } from "@ts5250/base";
import type { RequestOptions } from "./transport/host-connection.js";
/**
 * 20 バイトヘッダー＋LL/CP 形式のフレームを 1 行に整形する。
 *
 * **資格情報に関わる CP は必ず伏せる**（`MASKED_CP`）。置換値は seed 込みのハッシュで
 * 平文ではないが、生の資格情報由来の値をログに残さない。
 *
 * トレースは副次機能なので、**壊れたフレームでも例外を投げない**
 * （解析エラーは parseReply が PROTOCOL_ERROR として報告する責務）。
 */
export declare function formatFrame(direction: "send" | "recv", frame: Uint8Array, opts?: {
    maxValueBytes?: number;
}): string;
/**
 * フレームを debug に出す。**出力先が無ければ整形もしない**
 * （`isDebugEnabled()` は既定の no-op ロガーで false を返す）。
 */
export declare function traceFrame(log: CoreLogger, direction: "send" | "recv", frame: Uint8Array): void;
/**
 * 接続をトレース付きで包む。
 *
 * **呼び出しごとに `traceFrame` を書かない**——`request()` の呼び出しは 5 接続で
 * 12 箇所あり、1 箇所書き忘れると「そこだけ追えない」という気づきにくい穴になる。
 * 接続を作るときに 1 度包めば、以降の全往復が自動で乗る。
 */
export declare function traced<T extends {
    request(frame: Uint8Array, opts?: RequestOptions): Promise<Uint8Array>;
    requestStream(frame: Uint8Array, onFrame: (f: Uint8Array) => boolean): Promise<void>;
}>(conn: T, log: CoreLogger): T;
//# sourceMappingURL=frame-trace.d.ts.map