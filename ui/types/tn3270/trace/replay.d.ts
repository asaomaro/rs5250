import type { Transport } from "../transport/types.js";
import { type TraceEntry } from "./trace.js";
/**
 * 記録した受信バイトを再生する Transport。**ネットワークもホストも要らない。**
 *
 * `Tn3270Session.attach()` にそのまま載る——`inbound` を無状態にしてある（design D9）ので、
 * **replay と実接続で挙動が分かれる余地が無い**。これが回帰資産の土台になる。
 *
 * 送信は捨てずに `sent` へ溜める（送信バイトの照合に使える）。
 */
export declare class ReplayTransport implements Transport {
    private readonly inbound;
    readonly sent: Uint8Array[];
    private dataFn;
    private closeFn;
    private started;
    constructor(inbound: Uint8Array[]);
    /** JSONL の記録から `in` 方向だけを取り出して作る */
    static fromEntries(entries: readonly TraceEntry[]): ReplayTransport;
    send(data: Uint8Array): void;
    close(): void;
    onData(fn: (data: Uint8Array) => void): void;
    onClose(fn: (reason: string) => void): void;
    onError(): void;
    /**
     * ハンドラ登録後に供給を始める。
     * **同期的に全部流す**——テストで待ちを書かずに済むようにするため。
     */
    start(): void;
}
//# sourceMappingURL=replay.d.ts.map