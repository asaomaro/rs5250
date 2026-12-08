/**
 * データストリームのキャプチャ（spec D10）。Transport 層の生バイトを方向付き JSONL で残す。
 * ファイル I/O は持たない（sink 注入。ファイル書き込みは呼び出し側 = capture スクリプト等の責務）。
 */
export interface TraceEntry {
    ts: string;
    dir: "rx" | "tx";
    /** 生バイト（hex）。masked の場合は省略 */
    hex?: string;
    /** 伏字化時のバイト数 */
    len?: number;
    masked?: boolean;
}
export interface TraceRecorderOptions {
    /** 送信（tx）データの伏字化。Read 応答にはフィールド入力（パスワード含む）が乗るため既定 ON */
    maskTx?: boolean;
    /** 実行時に時刻を注入（テスト時に固定できる） */
    now?: () => string;
}
export declare class TraceRecorder {
    private readonly sink;
    private readonly maskTx;
    private readonly now;
    constructor(sink: (line: string) => void, opts?: TraceRecorderOptions);
    rx(data: Uint8Array): void;
    tx(data: Uint8Array): void;
    private write;
}
export declare function parseTraceJsonl(text: string): TraceEntry[];
export declare function bytesToHex(data: Uint8Array): string;
export declare function hexToBytes(hex: string): Uint8Array;
//# sourceMappingURL=trace.d.ts.map