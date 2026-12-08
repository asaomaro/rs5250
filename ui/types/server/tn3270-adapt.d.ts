import type { ScreenSnapshot } from "@ts5250/tn5250";
import type { Tn3270Session } from "@ts5250/tn3270";
import type { AidKey as Aid3270 } from "@ts5250/tn3270";
import type { WsKeyField } from "./ws-messages.js";
/**
 * **3270 セッションを Web の口に合わせる薄い層。**
 *
 * `server` と `web-ui` が話す画面型は `@ts5250/tn5250` の `ScreenSnapshot`。
 * 3270 の型は**極めて近い**ので、**ここ 1 か所で変換**して web-ui を無改修のままにする
 * （spec D2）。
 *
 * **変換をここに置く理由**——`tn5250` と `tn3270` は**兄弟パッケージで相互参照禁止**
 * （`dependency-direction.test.ts`）。両方を知ってよいのは上位の `server` だけ。
 */
/** web-ui が受け取れるモデル（spec D3） */
export type Model3270Web = 2 | 5;
export declare function toWireScreen(session: Tn3270Session, sessionId: string): ScreenSnapshot;
/**
 * 押されたキーを**どう送るか**。
 *
 * - `aid` … その AID をそのまま送る
 * - `functionKey` … **5250 の F キー**として送る（IBM i では `PA1` ＋ `PFn` の 2 往復）
 */
export type Key3270Plan = {
    kind: "aid";
    aid: Aid3270;
} | {
    kind: "functionKey";
    n: number;
};
/**
 * WS のキー名 → 送り方。
 *
 * ## なぜホストの種類で変わるのか
 *
 * **IBM i では 3270 の `PFn` は F キーではない。** `PF3` は「画面の消去」で、
 * F1〜F12 を押すには `PA1` ＋ `PFn` を送る。メインフレーム（z/OS / TK4-）は
 * `PFn` がそのまま Fn。**同じ表を両方に当てると必ずどちらかが壊れる。**
 *
 * ## ページ送りは F7 / F8 ではない
 *
 * IBM i の `PF7` / `PF8` は「前ページ・キー / 次ページ・キー」そのもの。
 * **F7 / F8 として送ってはならない**（`PA1` を前置すると別のキーになる）。
 * メインフレームでも `PF7` / `PF8` が慣行なので、どちらも素の AID を送る。
 */
export declare function planKey3270(key: string, isIbmI: boolean): Key3270Plan;
/**
 * 入力欄への書き込み。
 *
 * `field` は**添字**または**行桁**。どちらも今の画面の欄一覧から解決する。
 * 書き込みは **カーソルを欄の先頭へ置いて `eraseEof()` → `type()`**——3270 の `type()` は
 * 欄の種類（素／混在入力／DBCS 欄）を見て日本語を撥ねたり `SO`/`SI` で包んだりするので、
 * こちらで文字を作り分けない。
 *
 * **消してから打つ理由**——`value` は「欄の**完全な**値」（web-ui は打鍵のたびに欄全体を
 * `edits` に載せ、送信時にその値を送る）。5250 の口（`Session.setField` → `setFieldValue`）は
 * **欄まるごと置き換える**ので、3270 も同じ意味にしないと web-ui から見て挙動が食い違う。
 * ところが 3270 の `type()` は**カーソル位置から上書きするだけ**なので、消さずに打つと
 * 前の値の末尾が残る（実機 IBM i: `EDTLIBLZ` の上に `CCC` を打つと **`CCCLIBLZ`** が
 * ホストへ届いた）。
 *
 * 消し方は `eraseEof`＝**NUL 埋め**（空白ではない）。3270 の Read Modified は NUL の桁を
 * 丸ごと飛ばすので、打たれていない桁はホストへ送られない＝実機の 3270 端末（s3270）と同じ。
 * `eraseEof` は MDT も立てるため、**空文字（欄を空にして送る）もホストへ届く**
 * ——`type("")` だけでは何も起きず、前の値がそのまま送られていた。
 */
export declare function applyFields(session: Tn3270Session, fields: readonly WsKeyField[]): void;
//# sourceMappingURL=tn3270-adapt.d.ts.map