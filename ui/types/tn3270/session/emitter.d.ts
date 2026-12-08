/**
 * 最小のイベント発火。
 *
 * 外部依存を持ち込まないため自前で持つ（`@ts5250/tn5250` の同名クラスと同型・
 * decisions D2 と同じ「まず複製する」判断）。
 */
export declare class Emitter<M extends Record<string, unknown[]>> {
    private handlers;
    on<K extends keyof M>(event: K, fn: (...args: M[K]) => void): void;
    emit<K extends keyof M>(event: K, ...args: M[K]): void;
}
//# sourceMappingURL=emitter.d.ts.map