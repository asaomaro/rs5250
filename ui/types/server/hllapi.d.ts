import type { AuthUser } from "./auth.js";
import type { SessionEntry, SessionManager } from "./session-manager.js";
import { type HllapiRequest, type HllapiResponse } from "./hllapi-types.js";
/** 短縮名 1 文字（`A`〜`Z`） */
type PsName = string;
/** HLLAPI の接続 1 つぶん。**Rust ではなくここが持つ** */
interface Connection {
    sessionId: string;
    /** 論理カーソル（1 起点の通し番号）。`Set Cursor` と移動ニーモニックで動く */
    cursor: number;
    /**
     * **打ったまま欄を出ていない右寄せ・符号付き数値の欄**（欄の番号。ACS の欄ごとの `fieldExitReqFlag` が下りている欄。`20260928-hllapi-exit-required`）。
     * その欄にカーソルを置いたまま AID を押すと ACS はエラー 0x20（0020）で送らない。打鍵で欄の終わりに着くか、Tab・Backtab・Home・上下の矢印で
     * その欄に着き直すと上がる（`Set Cursor`〔ECL の `SetCursorPos`〕と左右の矢印では上がらない——実機の ACS のコア。`scripts/acs-probe/exit-required-aid.txt`）
     */
    unexited?: number;
}
/**
 * 呼び出しをまたいで残る状態。
 *
 * **プロセス内で 1 つ**（`SessionManager` と同じ寿命）。
 * 認証が有効なら利用者ごとに分ける——他人のセッションへ短縮名で届かないようにする。
 */
export declare class HllapiState {
    private readonly byUser;
    private keyOf;
    connections(user?: AuthUser): Map<PsName, Connection>;
    /**
     * 予約の持ち主としての識別子。
     *
     * **利用者ごとに 1 つ**——短縮名の対応表と同じ粒度にする。接続層は状態を持たないので、
     * 同じ利用者の HLLAPI 呼び出しは**別プロセスからでも同じ自動化の続き**として扱う
     * （実機で「別プロセスから Connect し直せる」ことを確認済み）。
     * プロセスごとに分けると、落ちて上がり直した自動化が自分の予約に弾かれる。
     */
    holderOf(user?: AuthUser): string;
}
/** 予約中であることを利用者に見せる名前 */
export declare const HLLAPI_RESERVATION_LABEL = "HLLAPI";
/**
 * 画面に出す「誰が操作しているか」。
 *
 * **自分以外のセッションを触るときは、操作している人の名前を出す。**
 * 管理者は他人のセッションへ届く（`assertOwner` が admin を通す）。支援としては正当だが、
 * **触られた側に「HLLAPI が自動操作中です」としか出ないのは不親切で、無断操作の抑止にもならない**。
 *
 * 自分のセッションなら仕組みの名前だけ——自分の操作に自分の名前を出しても情報が無い。
 */
export declare function reservationLabel(entry: SessionEntry, user?: AuthUser): string;
export interface HllapiDeps {
    sessions: SessionManager;
    state: HllapiState;
    /** テストから待ち時間を差し替える */
    sleep?: (ms: number) => Promise<void>;
}
/**
 * 機能番号で分岐する唯一の入口。
 *
 * **`data` の中身をログに出さない**——サインオン画面への入力が通るため（spec「秘密の扱い」）。
 */
export declare function callHllapi(deps: HllapiDeps, req: HllapiRequest, user?: AuthUser): Promise<HllapiResponse>;
/**
 * セッションが指定に当たるか。**大文字小文字は無視する**（VBA から書く名前なので）。
 *
 * 当てられるもの:
 *
 * - 実行中のセッション id（起動のたびに変わる。`Query Sessions` で見える）
 * - セッション設定の参照（`srv:<id>` / `own:<id>`）
 * - **設定上の名前**（利用者が付けた名前。これが一番書きやすい）
 * - `<システム参照>/<名前>`（名前が複数のシステムで重なるとき）
 */
export declare function matchesTarget(entry: SessionEntry, spec: string): boolean;
export {};
//# sourceMappingURL=hllapi.d.ts.map