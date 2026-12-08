/**
 * **定義の変更を動いているサービスに反映する**（`20260801-service-reconcile`）。
 *
 * `20260801-boot-autostart`（#257）は**起動時に 1 回だけ**定義を読む。そのため
 * 定義を足しても再起動まで上がらず、消しても動き続け、直しても**古い設定のまま**だった。
 * 一覧（#259）には定義が出るので、「自動」と書いてあるのに上がっていない、という
 * **画面と実体の食い違い**が起きる。
 *
 * ## 何をするか
 *
 * | 変更 | 振る舞い |
 * |---|---|
 * | 作成（サービス ✅ ＋ 自動 ✅） | **立ち上げる** |
 * | 削除 | **止めて実体ごと捨てる**（定義が無いのに動き続けるのは筋が通らない） |
 * | サービス ☐ に変更 | **止める**（常駐の意図が取り消された） |
 * | 接続設定の変更 | **止めない**。次に開始したとき効くよう**開き直しの材料だけ差し替える** |
 *
 * ## なぜ設定変更で止めないのか
 *
 * 動いているプリンターを落とすと、その瞬間に流れている帳票の受け取りが切れる。
 * 名前の打ち間違いを直しただけで業務が止まるのは割に合わない。
 *
 * 代わりに `stale` を立てて画面に出す——**「直したのに効いていない」を黙らせない**のが要点で、
 * 反映するかどうか（＝いつ止めてよいか）は利用者が決める。
 *
 * ## 失敗しても呼び出し元を巻き添えにしない
 *
 * これは**設定の保存が終わったあとの後始末**である。ここで投げると、保存は成功したのに
 * API が 500 を返す——利用者から見て「保存できたのか分からない」が一番困る。
 */
import type { ConfigResolver } from "./config-resolver.js";
import type { SessionManager } from "./session-manager.js";
import type { WatchRegistry } from "./watch-registry.js";
export interface ServiceReconcileDeps {
    resolver: ConfigResolver;
    sessions: SessionManager;
    watches?: WatchRegistry;
}
/** 定義に起きたこと。`removed` は解決できないので、他と分けて扱う必要がある */
export type SessionChange = "saved" | "removed";
export interface ReconcileResult {
    /** 立ち上げた */
    started?: boolean;
    /** 止めた（サービス ☐ になった・消された） */
    stopped?: boolean;
    /** 動いたまま設定だけ差し替えた（**反映には開始し直しが要る**） */
    stale?: boolean;
    /** 何もしなかった理由（対象外・失敗）。**投げずに残す** */
    skipped?: string;
}
/**
 * 1 つの定義について、動いている実体を定義に合わせる。
 *
 * **決して投げない。** 呼び出し元は設定の保存経路で、そこを巻き添えにしない。
 */
export declare function reconcileService(deps: ServiceReconcileDeps, ref: string, change: SessionChange): Promise<ReconcileResult>;
//# sourceMappingURL=service-reconcile.d.ts.map