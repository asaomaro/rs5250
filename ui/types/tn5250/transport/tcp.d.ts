import type { TcpKeepAliveOptions } from "@ts5250/base";
import type { Transport } from "./types.js";
export interface TcpConnectOptions {
    host: string;
    port: number;
    /** TCP 接続確立までのタイムアウト（既定 15 秒） */
    connectTimeoutMs?: number;
    /** TLS（telnet over SSL）。true で既定検証、オブジェクトで詳細指定 */
    tls?: boolean | {
        rejectUnauthorized?: boolean;
        ca?: string | string[];
    };
    /**
     * TCP キープアライブを入れるか（このトランスポート自体の既定は true）。
     * **5250 の表示セッションとプリンターは既定で false にして呼ぶ**（`Session5250`・`PrinterSession` の `keepAlive`。共通の `tcpKeepAliveArgs` の既定値）。
     */
    keepAlive?: boolean;
    keepAliveOptions?: TcpKeepAliveOptions;
}
/**
 * TCP キープアライブを始めるまでの無通信時間。
 *
 * ⚠ **これが無いと、無通信の接続が黙って死ぬ。** 5250 は「何も届かないのが正常」な
 * 使い方（常駐プリンター・帳票待ち）があり、その間パケットが 1 つも流れない。
 * 途中の NAT やファイアウォールがその接続を落としても、**どちらの端も気づかない**
 * ——送ろうとして初めて分かる。
 *
 * 実機で測って分かった（2026-08-22・`scripts/measure-printer-idle-drop.mjs`）:
 * 常駐プリンターは **15 分のアイドルで届かなくなる**。同じ実機で待ち行列監視は
 * 45 分を越えられており、**あちらはホストサーバー側の接続でキープアライブが入っていた**
 * （`hostserver/src/transport/host-connection.ts` の `setKeepAlive(true, 60_000)`）。
 * こちらだけ入っていなかった。
 *
 * ⚠ **効き方は 2 つあり、主役は前者**:
 *
 *   1. **経路上の機器に「使っている」と見せ続ける**——NAT やファイアウォールの
 *      アイドル表を更新するので、そもそも落とされない
 *   2. 落とされた場合に**気づけるようにする**——探査の間隔と回数は `keepAliveOptions` で設定でき、
 *      死んだと判定するまで**さらに数分**かかる（Linux の既定で 75 秒 × 9 回）。
 *      その間に届いた帳票は取りこぼす。だから「気づく」に頼らず「落とされない」を狙う
 *
 * 既定の開始待ちはホストサーバー側と共通（`@ts5250/base` の `tcpKeepAliveArgs`）。
 */
/** 平文 TCP / TLS の Transport 実装（node:net・node:tls） */
export declare class TcpTransport implements Transport {
    private readonly socket;
    private dataFn;
    private closeFn;
    private errorFn;
    private closed;
    private constructor();
    static connect(opts: TcpConnectOptions): Promise<TcpTransport>;
    private static connectPlain;
    private static connectTls;
    send(data: Uint8Array): void;
    close(): void;
    onData(fn: (data: Uint8Array) => void): void;
    onClose(fn: (reason: string) => void): void;
    onError(fn: (err: Error) => void): void;
    private emitClose;
}
//# sourceMappingURL=tcp.d.ts.map