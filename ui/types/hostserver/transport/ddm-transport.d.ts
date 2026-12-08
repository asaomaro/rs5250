import type { TcpKeepAliveOptions } from "@ts5250/base";
import type { HostTlsOptions } from "./host-connection.js";
export interface DdmTransportOptions {
    host: string;
    port: number;
    tls?: boolean | HostTlsOptions;
    timeoutMs?: number;
    /**
     * **TCP キープアライブを入れるか**（既定 false。ACS 同梱の `jt400` も既定で入れない——`SocketProperties` の `keepAlive` は設定しなければ JVM の既定）。
     * 入れると一時的な回線断で無通信のあいだに探査が失敗して接続が落ちる（既定では Windows は 10 秒ほど）。**常駐の待ち受け**（DTAQ の `wait=-1`・メッセージ待ち）が
     * 途中の機器に無通信の接続を落とされる環境だけ true にする（セッション設定 `keepAlive`。`20260930-hostserver-keepalive-off`）
     */
    keepAlive?: boolean;
    keepAliveOptions?: TcpKeepAliveOptions;
}
export interface DdmTransport {
    /** フレームを送る（応答は待たない） */
    send(frame: Uint8Array): void;
    /** 次の完全なフレームを受け取る */
    receive(): Promise<Uint8Array>;
    close(): void;
}
export declare function openDdmTransport(opts: DdmTransportOptions): Promise<DdmTransport>;
//# sourceMappingURL=ddm-transport.d.ts.map