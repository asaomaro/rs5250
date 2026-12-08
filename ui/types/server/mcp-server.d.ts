import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { type ToolDeps } from "./mcp-tools.js";
/**
 * ツール登録済みの McpServer を生成する（stdio・HTTP の両方から使う）。
 *
 * 5250 経由（`mcp-tools`）とホストサーバー経由（`host-server-tools`）を**ここで合流させる**。
 * 片方がもう片方を import すると循環参照になるため、登録の呼び出しはこの 1 箇所に置く。
 */
export declare function buildMcpServer(deps: ToolDeps): McpServer;
//# sourceMappingURL=mcp-server.d.ts.map