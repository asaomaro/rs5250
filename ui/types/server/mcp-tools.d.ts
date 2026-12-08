import type { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { SessionManager } from "./session-manager.js";
import type { ConfigResolver } from "./config-resolver.js";
import type { AuthUser } from "./auth.js";
export interface ToolDeps {
    sessions: SessionManager;
    /** 接続設定の唯一の解決点（system / session 参照 → 接続オプション） */
    resolver: ConfigResolver;
    version: string;
    /** 認証時の呼び出しユーザー（per-user 分離）。未認証/OFF は undefined */
    user?: AuthUser;
    /**
     * データ待ち行列の受信待機秒の上限（未指定なら既定 60 秒）。
     * **HTTP ルートと同じ歯止めを MCP にも効かせるため**——ここが無いと `--dtaq-max-wait` で
     * 締めた上限が /mcp 経路だけ効かず、MCP から既定 60 秒まで待ててしまう。
     */
    dtaqReceiveMaxWaitSec?: number;
}
/**
 * MCP が取る予約の期限。**HLLAPI の 2 分とは別**。
 *
 * HLLAPI は利用者が `Reserve` で明示的に取り、長い自動化の間ずっと保つ。
 * MCP は道具の側が勝手に取るので、**書き終えたらすぐ手放したい**。
 * 呼び出しのたびに延びるので、連射は 1 回の「MCP が操作中」に見え、終われば黙って消える。
 *
 * 実機の 1 往復は 1〜7 秒かかることがある（`scripts/README.md`）。
 * 途中で解けて覆いが点滅しないよう、そこに余裕を足した値にする。
 */
export declare const MCP_RESERVATION_TTL_MS = 15000;
/**
 * エラーを MCP の isError レスポンスに変換する。
 *
 * `SqlError` / `CommandError` は **診断に効く追加情報を型として持っている**ため、
 * code/message に潰さず載せる（SQLCODE を見ないと文法誤りと権限不足が区別できない）。
 *
 * ## ⚠ エラー時に `structuredContent` を返してはならない
 *
 * 以前は `structuredContent: { error: … }` を返していたが、**`outputSchema` を宣言している
 * ツールがエラーを返すと、MCP クライアント側が例外を投げて呼び出しごと失敗していた**。
 *
 * SDK は `structuredContent` があれば **`isError` に関わらず** `outputSchema` で検証する
 * （`@modelcontextprotocol/sdk` の `client/index.js`。コメントは「エラー時は検証しない」と
 * 書いてあるが、実装は `if (result.structuredContent)` だけを見ている）。
 * エラーの形（`{error:…}`）は当然どのツールのスキーマにも合わないので、
 * `InvalidParams` になる。
 *
 * **`listTools()` を呼んだクライアントでだけ起きる**ため気づきにくい——検証子はツール一覧から
 * 作られるので、一覧を取らないクライアントでは素通りする。実クライアントは必ず一覧を取る。
 * `20260802-sql-visual-explain` の MCP 実機検証で `host_sql` の誤り経路を叩いて判明した。
 *
 * よって**構造化データは載せず、テキストに畳む**（MCP の `isError` は本来テキストで伝える形）。
 * 追加情報は読めるようにテキストへ併記する。
 */
export declare function errorResult(err: unknown): {
    isError: true;
    content: {
        type: "text";
        text: string;
    }[];
};
/**
 * 10 個の MCP ツールを McpServer に登録する（spec「MCP ツール」）。
 * 全ツール zod 入力スキーマ＋outputSchema、画面を返すものは text+structuredContent。
 * 認証情報はツール引数に取らない（D13）。サインオンは profile 経由（自動）か signon ツール（画面フィールド）。
 */
export declare function registerTools(server: McpServer, deps: ToolDeps): void;
//# sourceMappingURL=mcp-tools.d.ts.map