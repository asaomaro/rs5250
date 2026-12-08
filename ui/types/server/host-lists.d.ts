/**
 * ジョブ・オブジェクト・ユーザー一覧の API。
 *
 * ホストサーバー（コマンドサーバー）経由で取得する。**接続を持つユーザーなら誰でも使える**——
 * 見える範囲は IBM i の権限が決めるため、アプリ側で追加の制限は掛けない
 * （一般ユーザーは自分のジョブとアクセスできるオブジェクトしか見えない）。
 *
 * 操作（ジョブの保留・解放・終了、オブジェクト削除）も同じ経路で行う。
 * 失敗は IBM i のメッセージ ID とともに返す。
 */
import { Hono } from "hono";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
export interface HostListDeps {
    /** 接続設定の唯一の解決点 */
    resolver: ConfigResolver;
}
export declare function registerHostListRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HostListDeps): void;
//# sourceMappingURL=host-lists.d.ts.map