import type { TcpKeepAliveOptions } from "@ts5250/base";
import { type HostTlsOptions } from "../transport/host-connection.js";
import type { CreateOptions, DtaqAttributes, DtaqEntry, ReadOptions } from "./dtaq-types.js";
export interface DtaqConnectOptions {
    host: string;
    user: string;
    password: string;
    port?: number;
    tls?: boolean | HostTlsOptions;
    /**
     * **TCP キープアライブを入れるか**（既定 false。ACS 同梱の `jt400` も既定で入れない——`SocketProperties` の `keepAlive` は設定しなければ JVM の既定）。
     * 入れると一時的な回線断で無通信のあいだに探査が失敗して接続が落ちる（Windows は 10 秒ほど）。**常駐の待ち受け**（DTAQ の `wait=-1`・メッセージ待ち）が
     * 途中の機器に無通信の接続を落とされる環境だけ true にする（セッション設定 `keepAlive`。`20260930-hostserver-keepalive-off`）
     */
    keepAlive?: boolean;
    keepAliveOptions?: TcpKeepAliveOptions;
    resolvePort?: boolean;
    timeoutMs?: number;
}
export declare class DtaqConnection {
    private readonly conn;
    readonly host: string;
    readonly port: number;
    private closed;
    private constructor();
    static connect(opts: DtaqConnectOptions): Promise<DtaqConnection>;
    /** データを積む */
    write(name: string, library: string, entry: Uint8Array, key?: Uint8Array): Promise<void>;
    /**
     * データを取り出す／覗く。空（またはタイムアウト）なら undefined。
     *
     * 待機時間に応じて**この往復だけ** read タイムアウトを変える（無限待ち・長い待機のため）。
     * 応答レイアウトは実機で確定済み（research F2）。
     */
    read(opts: ReadOptions): Promise<DtaqEntry | undefined>;
    create(opts: CreateOptions): Promise<void>;
    deleteQueue(name: string, library: string): Promise<void>;
    clear(name: string, library: string, key?: Uint8Array): Promise<void>;
    /** キューの属性を取得する */
    attributes(name: string, library: string): Promise<DtaqAttributes>;
    close(): void;
    get isClosed(): boolean;
    private assertOpen;
}
//# sourceMappingURL=dtaq-connection.d.ts.map