/**
 * 最小の型付きイベントエミッタ（ピュア実装）。
 * node:events を使わないのは core のピュアロジック層規約のため（ブラウザ互換も保つ）。
 */
export declare class Emitter<E extends Record<string, unknown[]>> {
    private listeners;
    on<K extends keyof E>(event: K, fn: (...args: E[K]) => void): this;
    off<K extends keyof E>(event: K, fn: (...args: E[K]) => void): this;
    protected emit<K extends keyof E>(event: K, ...args: E[K]): void;
}
//# sourceMappingURL=emitter.d.ts.map