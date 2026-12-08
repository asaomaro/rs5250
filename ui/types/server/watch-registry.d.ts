import type { CommandConnection, DtaqConnection } from "@ts5250/hostserver";
import { type ConnectOptions } from "@ts5250/tn5250";
import { type AuthUser } from "./auth.js";
import type { ServiceState } from "./service-state.js";
import type { WatchSpec } from "./config-types.js";
import { type WatchItem, type WatchKind } from "./watch-source.js";
/**
 * 監視 1 本の状態。**停止と障害を区別する**（requirement「黙って止まらない」）。
 *
 * **プリンターと共有する語彙**（`service-state.ts`。`20260801-service-start-stop`）——
 * 別々の文字列を持たせると、同じことを表す語が 2 つになって UI が二重になる。
 * かつて `watching` と呼んでいたものが `listening`。
 */
export type WatchState = ServiceState;
/** API / WS へ出す監視 1 本 */
export interface WatchView {
    id: string;
    /** サービス型の種類（プリンターの常駐化は別作業） */
    kind: WatchKind;
    /** 由来のセッション設定参照（`srv:` / `own:`） */
    ref: string;
    /** 表示名（`ライブラリー/キュー`） */
    label: string;
    state: WatchState;
    /** `state === "error"` のときの理由（利用者に見せる） */
    error?: string;
    /** 累計受信件数（履歴の上限で落ちた分も含む） */
    received: number;
    startedAt: string;
    /** 所有者（認証時）。他人には見せない */
    owner?: string;
    /**
     * **定義が変わったが、いまの接続には効いていない**（`20260801-service-reconcile`）。
     * 開始し直せば消える（材料は差し替え済み）。プリンターと同じ扱い。
     */
    stale?: boolean;
    /**
     * **転送を諦めた件数**（`20260801-dtaq-webhook`）。
     *
     * **監視は消費する**ので、これは「失われたデータの数」である。0 でないなら
     * 画面で目立たせる必要がある——黙って消えたと気づかないのが一番悪い。
     */
    undelivered?: number;
    /** 転送が設定されているか（中身＝URL は出さない） */
    hasWebhook?: boolean;
}
/** 受信 1 件 */
export interface WatchEntryView {
    /** 監視ごとの連番（1 始まり）。履歴が落ちても番号は戻らない */
    seq: number;
    at: number;
    /** 本文（`encoding` で解いた文字列。`base64` のときは base64 文字列） */
    text: string;
    bytes: number;
    /** 送信者情報（save sender 有効なキューのみ） */
    sender?: string;
    /**
     * メッセージ待ち行列のときの付随情報。**キーが入っているので応答にそのまま使える**。
     * データ待ち行列には無い。
     */
    message?: WatchItem["message"];
}
/** 購読者へ流すイベント */
/**
 * 届いたエントリの転送先（`20260801-dtaq-webhook`）。
 *
 * **`deliver` は投げない・待たない。** 呼ぶのはキューの読み取りループなので、
 * ここで待つと受け手の遅さがホストの読み取りを塞ぎ、キューが溢れる。
 */
export interface WatchSink {
    deliver(entry: WatchEntryView, label: string): void;
    stop(): void;
    readonly stats: {
        failed: number;
        pending: number;
    };
}
export type WatchEvent = {
    type: "entry";
    watch: WatchView;
    entry: WatchEntryView;
} | {
    type: "state";
    watch: WatchView;
}
/**
 * 一覧そのものが変わった（定義の追加・削除・差し替え）。
 * **行が増減する変化は `state` では伝わらない**ので別に要る
 * （`20260801-service-reconcile`）。
 */
 | {
    type: "list";
};
export interface WatchRegistryOptions {
    /**
     * 同時監視数の上限（既定 4）。**監視 1 本＝ホストサーバー接続 1 本を占有する**
     * （待機中は他の要求を出せない）ので、無制限に張らせない。
     */
    maxWatches?: number;
    /** 履歴の保持件数（監視あたり。既定 200）。超えたら古いものから落とす */
    historyLimit?: number;
    /** データ待ち行列の接続を開く手段。**テストで偽の接続を差し込むための口** */
    connect?: (opts: ConnectOptions) => Promise<DtaqConnection>;
    /** メッセージ待ち行列の接続を開く手段（同上） */
    connectCommand?: (opts: ConnectOptions) => Promise<CommandConnection>;
    now?: () => number;
    /** 再接続の待ち（ms）。テストで縮める */
    backoffMs?: readonly number[];
    /** 待ちを挟む関数（テストで即時にする） */
    delay?: (ms: number) => Promise<void>;
}
export declare class WatchRegistry {
    private readonly watches;
    private readonly subscribers;
    private readonly maxWatches;
    private readonly historyLimit;
    private readonly openConn;
    private readonly openCmd;
    private readonly now;
    private readonly backoff;
    private readonly delay;
    constructor(opts?: WatchRegistryOptions);
    get size(): number;
    /**
     * 監視を始める。**最初の接続だけは待つ**——権限が無い・キューが無いといった
     * 「始められない理由」は呼び出し側（＝利用者の操作）に返したい。
     * 2 回目以降の張り直しは背後で行う。
     */
    start(opts: {
        ref: string;
        label: string;
        spec: WatchSpec;
        connect: ConnectOptions;
        owner?: string;
        /**
         * 届いたエントリの転送先（`20260801-dtaq-webhook`）。
         * **レジストリは HTTP を知らない**——責務は「ホストの待ち行列を読む」ことだけで、
         * 送信の再試行が混ざると両方が読みにくくなる
         */
        sink?: WatchSink;
    }): Promise<WatchView>;
    /**
     * **登録だけする**（接続しない）。プリンターの `openPrinter({ autoStart: false })` に当たる。
     *
     * `stopped` で置くので、**枠を占めない**（`listeningCount` は数えない）。
     * 立ち上げるかどうかは呼び出し側が `resume` で決める——「登録する」と「待ち受ける」を
     * 分けておくと、`自動で待ち受け開始 ☐` も、失敗しても一覧に残すことも、同じ形で書ける。
     */
    register(opts: {
        ref: string;
        label: string;
        spec: WatchSpec;
        connect: ConnectOptions;
        owner?: string;
        sink?: WatchSink;
    }): WatchView;
    /** 明示停止。印を立ててから接続を閉じる（印の意味は `Watch.stopping` の JSDoc） */
    /**
     * 待ち受けを止める。**レジストリからは消さない**——
     * 消すと一覧から落ちて、画面から**再開できなくなる**（`20260801-service-start-stop`）。
     *
     * 接続は手放す。**仕事は失われない**——待ち行列のエントリは読むまでキューに残るので、
     * 停止は「いま消費しない」であって「取りこぼす」ではない。
     * 資源を持たないので、上限の判定からも外れる。
     */
    stop(id: string, user?: AuthUser): void;
    /**
     * **開き直しの材料を差し替える**（`20260801-service-reconcile`）。
     *
     * 定義が直されたときに呼ぶ。**いまの接続は落とさない**——動いている監視を
     * 設定の保存で切ると、その瞬間に待っているエントリの受け取りが途切れる。
     *
     * @returns いま接続を持っていたか（＝新しい設定はまだ効いていない）
     */
    update(id: string, opts: {
        label: string;
        spec: WatchSpec;
        connect: ConnectOptions;
        sink?: WatchSink;
    }): boolean;
    /**
     * レジストリから**消す**。定義が消えたときだけ使う——
     * `stop` が残すのは「再開できるように」であって、定義ごと無くなったものは残す理由が無い。
     * **先に `stop` を呼ぶこと**（接続を持ったまま消すと掴んだ装置が返らない）。
     */
    remove(id: string): void;
    /**
     * 停止した監視を再開する。**保存してある spec と接続先で開き直す**ので、
     * 画面は id だけ知っていればよい。
     */
    resume(id: string, user?: AuthUser): Promise<void>;
    /**
     * **待ち受け中の数**（停止中・障害は数えない）。
     * 停止中はホストへの接続を持たないので、枠を占める理由が無い。
     */
    private listeningCount;
    list(user?: AuthUser): WatchView[];
    /**
     * 表示用の写し。**転送の実績はここで読む**（`20260801-dtaq-webhook`）。
     *
     * 到着時に写しておく形だと、**次のエントリが来るまで数が古いまま**になる——
     * 受け手が落ちて諦めたのに、キューが静かだと「未達 0 件」に見え続ける。
     * 失敗は「何も起きない」ときにこそ起きるので、**読むたびに聞く**のが正しい
     * （実機検証でここを踏んだ）。
     */
    private viewOf;
    history(id: string, user?: AuthUser): WatchEntryView[];
    /**
     * push の購読。戻り値を呼ぶと解除する。
     *
     * **`user` を渡すと、その利用者から見える監視のイベントだけが届く。**
     * 絞り込みをここで行うのは、所有の規則（`assertOwner`）が既にこのクラスにあるから
     * ——購読側で「自分のものか」を組み立て直すと規則が 2 か所になり、
     * イベントごとに一覧を作る無駄も生む。
     */
    subscribe(fn: (ev: WatchEvent) => void, user?: AuthUser): () => void;
    /** プロセス終了時に呼ぶ（テストの後片付けにも使う） */
    closeAll(): void;
    /** 所有者から見えるか（認証オフは全通過。`assertOwner` と同じ規則） */
    private canSee;
    private canSeeView;
    private emit;
    /**
     * 監視の本体。**エントリが来るまで無通信でブロックする**。
     *
     * 停止（`stopping`）なら黙って抜ける。それ以外の失敗は
     * 致命的なら `error`、一時的なら `reconnecting` にして張り直す。
     */
    private loop;
    /** 受信 1 件を履歴へ積んで配る。**上限を超えたら古いものから落とす**（監視は続く） */
    private push;
    private setState;
    /**
     * 種類ごとの「開き方・待ち方」を作る。**ここだけが種類を知っている。**
     *
     * 待機は常に無限（届くまで返らない）——常駐監視の本体で、
     * HTTP ルートの「無限待ち禁止」はここには適用しない（spec の非機能要件）。
     */
    private sourceFor;
}
//# sourceMappingURL=watch-registry.d.ts.map