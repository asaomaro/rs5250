import type { HostConnection } from "./transport/host-connection.js";
export interface StartServerOptions {
    user: string;
    password: string;
    /** signon サーバーから取得したパスワードレベル */
    passwordLevel: number;
}
export interface StartServerResult {
    /**
     * このサーバー接続を処理するジョブ（`832122/QUSER/QZDASOINIT` の形）。
     *
     * 要求で `CLIENT_ATTR_RETURN_JOB_INFO` を立てているので応答に載っている。
     * **障害切り分けで実機側のジョブと突き合わせるのに要る**ので捨てない。
     * 応答に無ければ undefined（相手の版によっては返らないことがある）。
     */
    jobName?: string;
}
/**
 * ホストサーバーを開始する（認証込み）。
 *
 * @param serverId データストリーム上のサーバー ID（database は 0xE004）
 */
export declare function startHostServer(conn: HostConnection, serverId: number, opts: StartServerOptions): Promise<StartServerResult>;
//# sourceMappingURL=server-connect.d.ts.map