/** ポートマッパーの待ち受けポート */
export declare const PORT_MAPPER_PORT = 449;
/** 問い合わせ可能なホストサーバー */
export type HostService = "signon" | "database" | "command" | "file" | "ddm" | "print" | "dataQueue";
/**
 * ポートマッパーに渡すサービス名。
 *
 * **TLS では末尾に "-s" を付ける**（`as-signon` は平文 8476、`as-signon-s` が TLS 9476）。
 * 付け忘れると平文ポートが返り、そこへ TLS を張ろうとして接続が切られる。
 */
export declare const SERVICE_NAME: Record<HostService, string>;
/** ポートマッパーを使わない場合の既定ポート（平文 / TLS） */
export declare const DEFAULT_PORT: Record<HostService, {
    plain: number;
    tls: number;
}>;
export interface ResolvePortOptions {
    timeoutMs?: number;
    /** TLS 用のポートを問い合わせる（サービス名に "-s" を付ける）。既定 false */
    tls?: boolean;
    /**
     * ポートマッパー自身の待ち受けポート。既定 449。
     * SSH トンネル等で転送している場合に指定する。
     */
    mapperPort?: number;
}
/**
 * サービスの待ち受けポートを問い合わせる。
 *
 * ポートマッパー自体は TLS を張らない（返るポート番号を使って本接続側で TLS を張る）。
 */
export declare function resolveServicePort(host: string, service: HostService, opts?: ResolvePortOptions): Promise<number>;
/** ポートマッパー応答（先頭 1 バイトの状態 ＋ 4 バイトのポート）を解釈する */
export declare function parseMapperResponse(response: Uint8Array, name: string, host: string): number;
//# sourceMappingURL=port-mapper.d.ts.map