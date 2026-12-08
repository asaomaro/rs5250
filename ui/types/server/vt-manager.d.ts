import type { TcpKeepAliveOptions } from "@ts5250/base";
import { VtSession, type VtEncoding, type VtSnapshot } from "@ts5250/vt";
/**
 * **VT セッションの保持。**
 *
 * `SessionManager`（5250）・`Tn3270Manager` とは**別に持つ**——3270 のときと同じ判断。
 * あちらの `SessionEntry.session` は `Session5250` 型で、`server` 全体と `ws-handler` が
 * その前提で書かれている。差し込むと影響が全域に及ぶ。
 *
 * ここが持たないもの（5250 側にはあるが VT では対象外。spec「対象外」）:
 * 予約・watch・PC コマンド・ジョブ情報・マクロ・自動サインオン・永続化。
 *
 * ## 配信は 1 フレームぶん溜めてから
 *
 * VT は**受信のたびに** `screen` を出す。`ls -R /` のような濁流では 1 秒に何百回も飛ぶので、
 * **16ms（1 フレーム）溜めて 1 通にまとめる**。溜めるのはここ 1 か所——購読側それぞれに
 * 書かせると、購読者が増えたときにタイマーがその数だけ走る。
 */
export interface VtEntry {
    id: string;
    session: VtSession;
    host: string;
    readOnly: boolean;
    owner?: string;
    connectedAt: string;
    encoding: VtEncoding;
    /** 画面が変わったときに呼ぶ購読者（ブラウザ 1 枚につき 1 つ） */
    subscribers: Set<(snap: VtSnapshot) => void>;
    /** タイトルが変わったときに呼ぶ購読者 */
    titleSubscribers: Set<(title: string) => void>;
    /** 閉じたときに呼ぶ購読者 */
    closeSubscribers: Set<(reason: string) => void>;
}
export interface OpenVtOptions {
    host: string;
    port?: number;
    rows?: number;
    cols?: number;
    encoding?: VtEncoding;
    /** 申告する端末タイプ。**IBM i には `["VT220"]`**（既定は xterm 系→VT 系の候補列） */
    terminalTypes?: readonly string[];
    /** IBM i にコードページを申告するための CCSID */
    ccsid?: number;
    deviceName?: string;
    scrollback?: number;
    tls?: boolean | {
        rejectUnauthorized?: boolean;
        ca?: string | string[];
    };
    readOnly?: boolean;
    owner?: string;
    connectTimeoutMs?: number;
    /** TCP キープアライブ（既定 false＝ACS と同じ。`VtSession` の `keepAlive`） */
    keepAlive?: boolean;
    keepAliveOptions?: TcpKeepAliveOptions;
}
export declare class VtManager {
    private readonly entries;
    private readonly timers;
    open(opts: OpenVtOptions): Promise<VtEntry>;
    /** 16ms ぶん溜めてから 1 通にまとめる（濁流でも毎秒 60 通で頭打ち） */
    private schedule;
    private flush;
    /** 所有者検査つきの取得。他人のセッションは見せない */
    get(id: string, owner?: string): VtEntry;
    close(id: string): void;
    closeAll(): void;
    get size(): number;
}
//# sourceMappingURL=vt-manager.d.ts.map