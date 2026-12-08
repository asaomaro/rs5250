import type { Session5250 } from "@ts5250/tn5250";
import type { ScreenHistoryEntry } from "@ts5250/tn5250";
/**
 * **画面履歴のリングバッファ**（自動操作のエビデンスを HTML に束ねるための記録）。
 *
 * `Session5250` は画面が更新されるたび `screen` イベントを出しており、`ws-handler` も
 * それを購読してブラウザへ push している。ここも同じ経路に相乗りするだけで、
 * 新しい通知の仕組みは要らない。流儀は `AuditBuffer`（`audit.ts`）に合わせている。
 *
 * ## 記録は「頼まれたときだけ」
 *
 * 全セッションを常時記録すると、**使いもしない画面のためにメモリを食い続ける**うえ、
 * 画面には利用者が打った値がそのまま写るので**秘密が黙って溜まる**。だから
 * 明示的に `start()` されるまで購読しない。
 *
 * ## 残さないもの
 *
 * `ScreenSnapshot` と直前に送った AID キーだけを持つ。**フィールドの入力値は持たない**
 * （監査ログがフィールド値を記録しない方針と揃える）。非表示欄は `nonDisplay` として
 * スナップショットの時点で既に伏せられている。
 */
export declare class ScreenRecorder {
    private readonly session;
    private readonly limit;
    private readonly now;
    private readonly frames;
    private listener;
    /** 次の画面に添える AID キー。`send_key` 等が押した直後に立てる */
    private pendingKey;
    /**
     * @param session 購読する対象
     * @param limit 保持する最大コマ数。あふれたら古いものから捨てる
     * @param now 記録時刻の採り方（テストで差し替える）
     */
    constructor(session: Session5250, limit?: number, now?: () => number);
    get recording(): boolean;
    get count(): number;
    /**
     * 記録を開始する。**開始時点の画面を 1 コマ目として入れる**——
     * 「何をする前の画面か」が無いと、以降の遷移が何から始まったのか読めない。
     * 既に記録中なら何もしない（二重購読を作らない）。
     */
    start(): void;
    /** 記録を止めて購読を外す。**コマは捨てない**（止めてから取り出せる） */
    stop(): void;
    /** 次に記録する画面へ添える送信キーを予告する（押した側が呼ぶ） */
    noteKey(key: string): void;
    /** 記録済みのコマ（古い順）。呼び出し側は読むだけ */
    snapshotFrames(): readonly ScreenHistoryEntry[];
    clear(): void;
    private push;
}
//# sourceMappingURL=screen-recorder.d.ts.map