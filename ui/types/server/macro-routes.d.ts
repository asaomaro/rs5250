/**
 * マクロ（画面操作の記録・再生）の CRUD API。
 *
 * 保管場所は個人設定と同じく**所有者付きの単一ファイル**（`macros.json`）なので、
 * `config-routes.ts` のような `source`（サーバー / 個人）の分岐は持たない。
 * 認可は `MacroStore` 側の `assertOwner` に集約する（経路ごとに書かない）。
 *
 * **秘密の出入りはこの 1 か所だけ**（spec D5）:
 *   - 入る: `POST` の `steps[].plainSecrets`。ストアが暗号化し、平文はその場で捨てる
 *   - 出る: **どこからも出ない**。応答は `PublicMacro`（`secretEnc` を落とした形）
 * 更新（PUT）を改名だけに絞っているのは、ステップの部分更新を許すと
 * 「秘密だけ差し替える」経路ができ、上の不変条件が崩れるため。差し替えは記録し直す。
 */
import type { Hono } from "hono";
import type { AuthVars } from "./auth.js";
import type { MacroStore } from "./macro-store.js";
export interface MacroRouteDeps {
    macros: MacroStore;
    /** 現在時刻（ms）。テストから差し替えられるようにする */
    now?: () => number;
}
export declare function registerMacroRoutes(app: Hono<{
    Variables: AuthVars;
}>, deps: MacroRouteDeps): void;
//# sourceMappingURL=macro-routes.d.ts.map