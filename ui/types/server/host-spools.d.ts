/**
 * pull 型スプールの取得（一覧・本文・PDF）。
 *
 * **push 型（`PrinterSession`）とは別系統**——あちらはプリンターセッションを開いている間に
 * 受信した帳票だけを持ち、過去のスプールは取れない（`/api/spool/:sessionId/...`）。
 * こちらは任意の出力待ち行列から**既存の**スプールを検索・取得する。
 *
 * **接続種別が用途で違う**のがこのモジュールの肝:
 *   - 一覧 → コマンドサーバー（`openCommand`）
 *   - 本文 → ネットワーク印刷サーバー（`openNetPrint`）
 *
 * 共有関数（`listSpools` / `readSpoolPages`）を **HTTP ルートと MCP ツールの唯一の経路**にしている
 * （`host-upload.ts` と同じ方針。spec 方針1）。ロジックを二重に持つと、片方だけ直す事故が起きる。
 *
 * 監査は行わない——既存のホストサーバー系 HTTP ルート（host-lists / host-sql / host-upload）に
 * 倣う（spec 方針3）。HTTP 全体への監査導入は別課題。
 */
import { Hono } from "hono";
import { type LogicalPage } from "@ts5250/scs";
import { type SpoolEntry, type SpoolId, type SpoolListFilter } from "@ts5250/hostserver";
import { type ConnectOptions } from "@ts5250/tn5250";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
/** 一覧の既定件数。スプールは 1 件が重いので、他の一覧（200）より控えめにする */
export declare const DEFAULT_SPOOLS = 100;
/** 一覧の上限。host-sql の MAX_ROWS と同じ水準に揃える */
export declare const MAX_SPOOLS = 1000;
/** SCS デコードの既定 CCSID。`openNetPrint` の既定と揃える（5250 側の 37 とは別） */
export declare const DEFAULT_SPOOL_CCSID = 273;
export interface SpoolListPage {
    items: SpoolEntry[];
    /**
     * `max` で切られたか。UI は「先頭 N 件のみ表示」と断る。
     *
     * **総件数は返せない**——QGYOLSPL のリスト情報にある `total` は名前に反して
     * 「返した件数」と同値で、一致総数ではない（実機で確認。core の LIST_INFO のコメント参照）。
     * そのため「1234 件中 100 件」のような言い方はできない。
     */
    truncated: boolean;
}
/**
 * スプールを一覧する（コマンドサーバー経由）。
 *
 * 見える範囲は**資格情報の権限が決める**——一般ユーザーは自分のスプールのみ。
 * これは制約であって不具合ではないので、アプリ側で追加の制限は掛けない。
 */
export declare function listSpools(opts: ConnectOptions, filter: SpoolListFilter, max: number): Promise<SpoolListPage>;
/**
 * スプールの中身を論理ページとして読む（ネットワーク印刷サーバー経由）。
 *
 * PDF もテキストもここを通る——`renderSpoolPdf` が受け取る `LogicalPage[]` は
 * push 型と共通の型で、同じ `ScsDecoder` の出力なので**変換なしでそのまま渡せる**。
 */
export declare function readSpoolPages(opts: ConnectOptions, id: SpoolId, ccsid?: number): Promise<LogicalPage[]>;
export interface HostSpoolDeps {
    resolver: ConfigResolver;
}
export declare function registerHostSpoolRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HostSpoolDeps): void;
//# sourceMappingURL=host-spools.d.ts.map