/**
 * 最小のイベント発火。
 *
 * 外部依存を持ち込まないため自前で持つ（`@ts5250/tn5250` / `@ts5250/tn3270` の同名クラスと同型。
 * 20 行の型定義のために依存を 1 本増やす方が高くつく）。
 */
export declare class Emitter<M extends Record<string, unknown[]>> {
    private handlers;
    on<K extends keyof M>(event: K, fn: (...args: M[K]) => void): void;
    emit<K extends keyof M>(event: K, ...args: M[K]): void;
}
//# sourceMappingURL=emitter.d.ts.map