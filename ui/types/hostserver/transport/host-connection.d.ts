import type { TcpKeepAliveOptions } from "@ts5250/base";
export interface HostTlsOptions {
    rejectUnauthorized?: boolean;
    ca?: string | string[];
}
export interface HostConnectionOptions {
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
/** 1 往復ぶんの読み取りタイムアウトを上書きするオプション */
export interface RequestOptions {
    /**
     * **この 1 往復だけ**の read タイムアウト（ミリ秒）。省略時は接続既定（`timeoutMs`）のまま。
     * `0` を渡すとタイムアウトを無効化する（データ待ち行列の無限待ち `wait=-1` 用）。
     * 応答受信・失敗のいずれでも既定値に戻すので、次の要求は従来どおり。
     */
    readTimeoutMs?: number;
}
/** 1 往復ずつフレームをやり取りする接続 */
export interface HostConnection {
    /**
     * フレームを送り、対応する応答フレームを返す。
     *
     * `opts.readTimeoutMs` を渡すと**その往復だけ**ソケットの read タイムアウトを変える
     * （無限待ちや長い待機のため）。**省略時は接続を一切いじらない**ので、
     * 既存の全呼び出し（signon/SQL/IFS/command）は従来どおり `timeoutMs` で動く。
     */
    request(frame: Uint8Array, opts?: RequestOptions): Promise<Uint8Array>;
    /**
     * フレームを送り、**連鎖して返る複数の応答**を順に `onFrame` へ渡す。
     *
     * listFiles（0x000A）のように 1 エントリ = 1 応答フレームで返る要求のためのもの。
     * `request()` は 1 フレーム目だけを resolve して残りを捨ててしまう。
     *
     * **`onFrame` が `false` を返してよいのは、いま渡されたフレームがプロトコル上の終端**
     * （listFiles なら 0x8001）**のときだけ**。まだ続きが飛んでくる状態で `false` を返すと、
     * 残りのフレームが次の要求の応答として読まれ、以降すべてが 1 つずつずれる。
     * 件数を絞りたいときは受信側で打ち切らず、**要求側の maxCount** を使うこと。
     *
     * `onFrame` が例外を投げた場合、連鎖の途中で抜けたことになり残量が分からないため、
     * **この接続は以後使えなくなる**（次の要求は即座に失敗する）。呼び出し側は接続を閉じること。
     */
    requestStream(frame: Uint8Array, onFrame: (frame: Uint8Array) => boolean): Promise<void>;
    close(): void;
}
/** ホストサーバーへ接続する */
export declare function openHostConnection(opts: HostConnectionOptions): Promise<HostConnection>;
/**
 * ポートマッパー（既定 449）にサービス名を送り、生の応答（5 バイト）を得る。
 * 応答の解釈は `hostserver/port-mapper.ts` が行う（I/O と解釈を分ける）。
 *
 * ポートマッパーは 1 リクエストにつき 1 ソケットしか扱わないため使い捨てる。
 */
export declare function queryPortMapper(host: string, serviceName: string, port: number, timeoutMs: number, responseLen: number): Promise<Uint8Array>;
//# sourceMappingURL=host-connection.d.ts.map