import type { Transport } from "../transport/types.js";
import { type TraceEntry } from "./trace.js";
/**
 * trace JSONL を Transport として再生する（テスト用。実ホスト不要の回帰基盤 = spec D10）。
 * - rx エントリを順に onData へ流す
 * - tx エントリに当たったら停止し、クライアント側の send() を 1 回受けて次へ進む
 *   （記録時の送信チャンク割りと厳密一致は要求しない。masked でも進行できる）
 */
export declare class ReplayTransport implements Transport {
    private readonly entries;
    private readonly opts;
    readonly sentChunks: Uint8Array[];
    private idx;
    private started;
    private closed;
    private dataFn;
    private closeFn;
    constructor(entries: readonly TraceEntry[], opts?: {
        closeAtEnd?: boolean;
    });
    /** onData 登録後に呼ぶ。先頭から tx 手前までの rx を流す */
    start(): void;
    send(data: Uint8Array): void;
    close(): void;
    onData(fn: (data: Uint8Array) => void): void;
    onClose(fn: (reason: string) => void): void;
    onError(_fn: (err: Error) => void): void;
    /** 全エントリを消費し終えたか（テストのアサーション用） */
    get finished(): boolean;
    private advance;
    private emitClose;
}
//# sourceMappingURL=replay.d.ts.map