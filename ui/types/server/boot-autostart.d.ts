import type { ConfigResolver } from "./config-resolver.js";
import type { SessionManager } from "./session-manager.js";
import type { WatchRegistry } from "./watch-registry.js";
export interface BootAutoStartDeps {
    resolver: ConfigResolver;
    sessions: SessionManager;
    watches?: WatchRegistry;
}
export interface BootAutoStartResult {
    /** 立ち上げた数 */
    started: number;
    /** 失敗した定義（`ref` と理由）。**起動は止めない** */
    failed: {
        ref: string;
        error: string;
    }[];
    /** 対象外として飛ばした数（サービスでない・自動開始 ☐・個人設定） */
    skipped: number;
}
/**
 * 定義を読んでサービスを立ち上げる。**サーバーが待ち受けを始めた後に呼ぶ**
 * （繋ぎに行くのに時間がかかるので、HTTP の口を開けるのを待たせない）。
 */
export declare function startAutoServices(deps: BootAutoStartDeps): Promise<BootAutoStartResult>;
//# sourceMappingURL=boot-autostart.d.ts.map