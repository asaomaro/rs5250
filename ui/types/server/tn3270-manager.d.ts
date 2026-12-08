import type { TcpKeepAliveOptions } from "@ts5250/base";
import { Tn3270Session } from "@ts5250/tn3270";
import type { ScreenSnapshot } from "@ts5250/tn5250";
import { type Model3270Web } from "./tn3270-adapt.js";
/**
 * **3270 セッションの保持。**
 *
 * `SessionManager`（5250）とは**別に持つ**（spec D5）。あちらの `SessionEntry.session` は
 * `Session5250` 型で、`server` 全体と `ws-handler` がその前提で書かれている。
 * そこへ 3270 を差し込むと影響が全域に及ぶので、**プリンターセッションと同じ形**——
 * 別マネージャを立てて `ws-handler` が入口で振り分ける——に倣う。
 *
 * ここが持たないもの（5250 側にはあるが 3270 では対象外。spec 6）:
 * 予約・watch・PC コマンド・ジョブ情報・永続化。
 */
export interface Tn3270Entry {
    id: string;
    session: Tn3270Session;
    host: string;
    readOnly: boolean;
    owner?: string;
    connectedAt: string;
    /** 画面が変わったときに呼ぶ購読者（ブラウザ 1 枚につき 1 つ） */
    subscribers: Set<(screen: ScreenSnapshot) => void>;
}
export interface Open3270Options {
    host: string;
    port?: number;
    model?: Model3270Web;
    ccsid?: number;
    /** `true` か、証明書の扱いまで指定した形（5250 側の解決結果をそのまま渡せる） */
    tls?: boolean | {
        rejectUnauthorized?: boolean;
        ca?: string | string[];
    };
    readOnly?: boolean;
    owner?: string;
    connectTimeoutMs?: number;
    /** TCP キープアライブ（既定 false＝ACS と同じ。`Tn3270Session` の `keepAlive`） */
    keepAlive?: boolean;
    keepAliveOptions?: TcpKeepAliveOptions;
    /**
     * 装置名（LU 名）。**渡し方はホストで変わる**——IBM i は NEW-ENVIRON の `DEVNAME`、
     * それ以外は端末タイプの `@名前`。どちらにするかは telnet 層が交渉を見て決める。
     */
    deviceName?: string;
}
export declare class Tn3270Manager {
    private readonly entries;
    open(opts: Open3270Options): Promise<Tn3270Entry>;
    /** 所有者検査つきの取得。他人のセッションは見せない */
    get(id: string, owner?: string): Tn3270Entry;
    close(id: string): void;
    closeAll(): void;
    get size(): number;
}
//# sourceMappingURL=tn3270-manager.d.ts.map