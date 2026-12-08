/** TCP の生存確認の設定。端末プロトコルに属さないため各ライブラリで共有する。 */
export interface TcpKeepAliveOptions {
    /** 最後の通信から最初の確認まで（ms、秒単位）。既定 60000 */
    initialDelayMs?: number | undefined;
    /** 応答がない場合の確認間隔（ms、秒単位）。既定 1000 */
    intervalMs?: number | undefined;
    /** 応答なしを許容する確認回数。既定 10 */
    count?: number | undefined;
}
/** UI と通信層が共有する既定値。既存の既定の動作を維持する。 */
export declare const TCP_KEEPALIVE_DEFAULTS: {
    readonly initialDelayMs: 60000;
    readonly intervalMs: 1000;
    readonly count: 10;
};
/** Node 26.4 の引数へ変換する。無効値や秒未満の切り捨てで設定の意味を変えない。 */
export declare function tcpKeepAliveArgs(options?: TcpKeepAliveOptions): [true, number, number, number];
//# sourceMappingURL=tcp-keepalive.d.ts.map