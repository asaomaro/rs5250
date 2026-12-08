import type { Transport } from "../transport/types.js";
/**
 * 送受信バイトの記録。**言語非依存の JSONL** で残す（5250 / 3270 と同じ方式）。
 *
 * 1 行 1 レコードで `{ dir, seq, hex }`。これを replay に食わせれば
 * **docker もホストも無しで回帰が効く**——照合で一度確かめたバイト列を
 * そのまま単体テストの資産にできる。
 */
export interface TraceEntry {
    /** `in` = ホスト → 端末、`out` = 端末 → ホスト */
    dir: "in" | "out";
    seq: number;
    hex: string;
}
export declare class Trace {
    private entries;
    private seq;
    record(dir: "in" | "out", data: Uint8Array): void;
    get all(): readonly TraceEntry[];
    /** JSONL（1 行 1 レコード）へ */
    toJsonl(): string;
    /** JSONL から読む。空行は飛ばす */
    static fromJsonl(text: string): TraceEntry[];
    /** 指定方向のレコードだけをバイト列で取り出す */
    static recordsOf(entries: readonly TraceEntry[], dir: "in" | "out"): Uint8Array[];
}
/**
 * Transport を包んで記録する。
 * **透過的**——包んでも挙動は変わらないので、実接続にそのまま挟める。
 */
export declare function traced(transport: Transport, trace: Trace): Transport;
export declare function toHex(data: Uint8Array): string;
export declare function fromHex(hex: string): Uint8Array;
//# sourceMappingURL=trace.d.ts.map