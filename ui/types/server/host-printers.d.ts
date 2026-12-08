/**
 * **プリンターと待ち行列の一覧。定義が行で、実行状態を添える。**
 *
 * ## なぜ「実行中の列挙」では足りないか（`20260801-definition-based-listing`）
 *
 * **サービス ✅ ＋ 自動で待ち受け開始 ☐** の定義は、サーバー起動直後は何も動いていない。
 * 実行中だけを並べると**画面に出ないので「開始」を押せず、永久に起動できない**。
 * だから**定義を行にして、動いていなければ `stopped` として出す**。
 *
 * ## なぜブラウザ抜きで見えないと困るか
 *
 * 常駐にすると「ブラウザが居ない時間」が普通になる。自動出力の失敗は
 * `outputWarnings` に溜まるだけで、**誰も見ないまま溜まる**——
 * `20260801-printer-session-residency` で挙げた問題そのもの。
 *
 * ## 信頼境界
 *
 * **信頼設定の中身は出さない**——`autoPdfDir` のパスも `autoPrint` のプリンター名も、
 * 「持っているか（`hasOutput`）」に畳む。警告文にはパスが載りうるので、
 * 一覧そのものを所有で絞る（`listSessions` / `listPrinters` / `WatchRegistry.list`）。
 * **ルート側に認可の条件分岐を書かない**——散らすと食い違う。
 *
 * ## 直接接続は出さない
 *
 * 定義を持たない（ブラウザが host を直指定した）プリンターは、
 * 画面のセッションタブが持つもので**サービスの一覧ではない**。
 */
import type { Hono } from "hono";
import type { WatchKind } from "./watch-source.js";
import type { AuthVars } from "./auth.js";
import type { ConfigResolver } from "./config-resolver.js";
import type { SessionManager } from "./session-manager.js";
import type { WatchRegistry } from "./watch-registry.js";
import type { ServiceState } from "./service-state.js";
export interface HostServicesDeps {
    resolver: ConfigResolver;
    sessions: SessionManager;
    watches?: WatchRegistry;
    /**
     * サービスを**操作できる相手か**（＝サーバー設定を編集できるか）。
     *
     * 一覧そのものは誰にでも返すが（利用者の判断: 見るだけは許す）、
     * **理由の文面（`error` / `warnings`）は編集できる相手にだけ**——
     * 出力の警告文にはサーバー上のパスが載りうる。
     */
    canEditServer?: (c: {
        get: (k: "user") => AuthVars["user"];
    }) => boolean;
}
/** 一覧 1 行に共通する部分（プリンターと待ち行列で同じ形にする） */
interface ServiceRow {
    /** 定義の参照（`srv:` / `own:`）。**行の同一性はこれ** */
    ref: string;
    name: string;
    /** 待ち受けの状態。**一度も開いていない定義は `stopped`** */
    state: ServiceState;
    /** `state === "error"` のときの理由 */
    error?: string;
    /** サービスとして常駐する定義か */
    service: boolean;
    /** 開いた直後／起動直後に待ち受けを始める定義か（未設定は true） */
    autoStart: boolean;
    /** 動いている実体の id（動いていなければ無い） */
    id?: string;
    /**
     * **定義が変わったが、いまの接続には効いていない**（`20260801-service-reconcile`）。
     * 設定の保存で動いているものを落とさない代わりに、ここで知らせる
     */
    stale?: boolean;
    owner?: string;
}
export interface PrinterRow extends ServiceRow {
    /** 自動出力の設定を持つか。**中身（パス・プリンター名）は出さない** */
    hasOutput: boolean;
    /** 自動出力の実行時 有効/無効（動いているときだけ） */
    outputEnabled?: boolean;
    /** 累計受信数（**バッファから落ちた分も含む**） */
    receivedTotal?: number;
    /** いま保持している帳票の数（上限で古いものから落ちる） */
    buffered?: number;
    /** 直近の出力警告（**新しい順**）。溜まった古い失敗より、いま起きていることを先に */
    warnings?: {
        at: number;
        message: string;
    }[];
    /**
     * **出力に失敗してホストへの応答を止めている**（`20260921-printer-hold-response`）。止めている間ホストは次の帳票を送らないので、
     * 待ち受けていても届かない——`listening` のまま見せると気づけない（独立点検の指摘）。再試行・取消は開いた画面で選ぶ
     */
    held?: boolean;
}
export interface WatchRow extends ServiceRow {
    /**
     * 待ち受けの種類。**画面が注意書きを出し分けるのに要る**——
     * データ待ち行列は**消費する**（本番のコンシューマの取り分を奪う）が、
     * メッセージ待ち行列は `*SAME` で読むので消えない。同じ注意を出すと嘘になる
     */
    kind?: WatchKind;
    /** 待ち受け対象（`ライブラリー/キュー`） */
    label?: string;
    /** 転送が設定されているか（**URL は出さない**） */
    hasWebhook?: boolean;
    /**
     * **転送を諦めた件数**（`20260801-dtaq-webhook`）。
     * 監視は消費するので、これは**失われたデータの数**——0 でなければ目立たせる
     */
    undelivered?: number;
    /** 累計受信件数 */
    received?: number;
    /** いま履歴に残っている件数 */
    buffered?: number;
}
export declare function registerHostPrinterRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: HostServicesDeps): void;
export {};
//# sourceMappingURL=host-printers.d.ts.map