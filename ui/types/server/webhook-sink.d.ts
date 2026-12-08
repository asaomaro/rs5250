import type { WebhookConfig } from "./config-types.js";
import type { WatchEntryView } from "./watch-registry.js";
/** 諦めた 1 件。**本文の全文は持たない**（メモリに残す理由が無い） */
export interface UndeliveredEntry {
    seq: number;
    at: number;
    reason: string;
    /** 本文の先頭だけ */
    preview: string;
}
export interface WebhookStats {
    /** 送れた件数 */
    delivered: number;
    /** 諦めた件数（**上限で落ちた分も含む**） */
    failed: number;
    /** いま送信待ちの件数 */
    pending: number;
    /** 諦めた記録（**新しい順**） */
    undelivered: UndeliveredEntry[];
}
export interface WebhookSinkOptions {
    /** 差し替え可能にしてある（テストは偽の送信を渡す） */
    fetch?: typeof globalThis.fetch;
    delay?: (ms: number) => Promise<void>;
    now?: () => number;
    queueLimit?: number;
}
/**
 * 1 つの監視につき 1 つ。**直列に送る**——並べて送ると順序が崩れるうえ、
 * 受け手を並列数で殴ることになる。
 */
export declare class WebhookSink {
    private readonly ref;
    private readonly config;
    private readonly secret;
    private readonly queue;
    private readonly undelivered;
    private delivered;
    private failed;
    private running;
    private stopped;
    private readonly doFetch;
    private readonly delay;
    private readonly now;
    private readonly queueLimit;
    constructor(ref: string, config: WebhookConfig, secret: string | undefined, opts?: WebhookSinkOptions);
    get stats(): WebhookStats;
    /**
     * 1 件積む。**待たない・投げない**——呼ぶのはキューの読み取りループなので、
     * ここで待つと受け手の遅さがホストの読み取りを塞ぐ。
     */
    deliver(entry: WatchEntryView, label: string): void;
    /**
     * **プロセスを畳むときだけ呼ぶ**（`WatchRegistry.closeAll`）。未送分は失われる。
     *
     * **利用者の「停止」では呼ばない。** 読み取り済みのエントリはホスト側から既に消えているので、
     * そこで捨てれば**ただのデータの喪失**になる——「待ち受けを止める」は「これ以上読まない」
     * であって「読んだものを配らない」ではない（`stopPrinter` が受信済みの帳票を残すのと同じ）。
     */
    stop(): void;
    /** 直列に流す。既に走っていれば何もしない（冪等） */
    private pump;
    private attempt;
    /**
     * 諦めた 1 件を残す。**データは既に失われている**ので、ここでできるのは
     * 「失われたと分かるようにする」ことだけ——黙って消えないことが唯一の目的。
     */
    private record;
}
/**
 * 保存形から実行時の秘密を解く。**復号の失敗で監視ごと止めない**——
 * 秘密なしで送って受け手に断られるほうが、キューが溢れるより軽い
 * （`ConfigResolver.resolvePassword` と同じ考え方）。
 */
export declare function webhookSecret(cfg: WebhookConfig, decrypt: (enc: string) => string, warn: (msg: string) => void): string | undefined;
/**
 * 解決済みの設定から転送先を組む。**設定が無ければ `undefined`**——
 * 転送を設定していない監視は従来どおり（画面に出すだけ）。
 *
 * 3 か所（起動時の自動開始・WS からの開始・定義の反映）から呼ぶので、
 * **組み立てを 1 か所にする**——散らすと片方だけ転送が効かない、が生える。
 */
export declare function makeWatchSink(ref: string, webhook: {
    config: WebhookConfig;
    secret?: string;
} | undefined, opts?: WebhookSinkOptions): WebhookSink | undefined;
/** `http:` / `https:` の URL か。**保存時に弾く**（実行時に初めて失敗させない） */
export declare function invalidWebhookUrl(url: string): string | undefined;
//# sourceMappingURL=webhook-sink.d.ts.map