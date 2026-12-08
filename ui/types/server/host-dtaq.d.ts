/**
 * データ待ち行列（DTAQ）の HTTP ルート。
 *
 * 認可は他のホスト API と揃える——`c.get("user")` を `resolveSource()` に渡すだけで、
 * 実際に何を送受信できるかは IBM i 側の権限が決める。
 * 接続は要求ごとに開いて閉じる（`host-connect.ts` の規約）。
 *
 * **core は生バイトを扱い、テキスト⇄バイトの変換はここ（server）に置く**（spec の方針）。
 * `data`/`key` は `encoding` で解釈する: `utf8`（テキスト）/ `base64`（バイナリ）/
 * `ebcdic`（システム CCSID のキュー）。
 */
import type { Hono } from "hono";
import type { DtaqConnection } from "@ts5250/hostserver";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
import { openDtaq } from "./host-connect.js";
/**
 * データ待ち行列の受信待機秒の既定上限。
 * 受信ルートは wait + 猶予(10 秒) のあいだソケットを張るので、60 秒だと最長 70 秒。
 * 無限待ち（core の wait=-1）は HTTP/MCP からは使わせず、core API だけに残す。
 */
export declare const DEFAULT_DTAQ_RECEIVE_MAX_WAIT_SEC = 60;
export interface HostDtaqDeps {
    resolver: ConfigResolver;
    /** 受信の待機秒の上限。無限待ち（-1）を HTTP から許さないための歯止め */
    receiveMaxWaitSec: number;
    /**
     * 接続を開く手段。**テストで偽の接続を差し込むための口**。
     * 既定は実接続（`openDtaq`）。これが無いと、encoding 変換・wait クランプ・
     * エラー写像といった本体がどれも単体テストできない（入力検証しか通らない緑になる）。
     */
    connect?: (opts: Parameters<typeof openDtaq>[0]) => Promise<DtaqConnection>;
}
/** DTAQ で使う encoding。テキスト / バイナリ / システム CCSID */
export type DtaqEncoding = "utf8" | "base64" | "ebcdic";
/** テキスト（指定 encoding）をバイト列にする */
export declare function toBytes(text: string, encoding: DtaqEncoding): Uint8Array;
/** バイト列を指定 encoding の文字列にする */
export declare function fromBytes(bytes: Uint8Array, encoding: DtaqEncoding): string;
export declare function registerHostDtaqRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HostDtaqDeps): void;
//# sourceMappingURL=host-dtaq.d.ts.map