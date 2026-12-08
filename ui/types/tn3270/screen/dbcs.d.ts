import type { Screen3270 } from "./buffer.js";
/**
 * **DBCS の対をバッファ全体で決める。**
 *
 * x3270 の `ctlr_dbcs_postprocess`（`Common/ctlr.c`）と同じ位置づけ——
 * 書き込みが終わるたびに画面を 1 周し、桁ごとに「左半分・右半分・宙に浮いた左半分」を決める。
 * 表示にも送信にも効くので、**snapshot だけの都合ではない**。
 */
/** 桁ごとの DBCS 状態 */
export declare const DB: {
    readonly NONE: 0;
    readonly LEAD: 1;
    readonly TAIL: 2;
    readonly DEAD: 3;
};
/**
 * **DBCS の対として成立するバイト対か。**
 *
 * 両方が 0x40〜0xfe に収まっていること——これだけ。
 * 成立しない対は**空白 2 桁**として描く（s3270 は対のバイトを空白に置き換える）。
 * DBCS 区間が終わらないまま NUL の海に出たとき、ここで止まる。
 */
export declare function validDbcsPair(lead: number, tail: number): boolean;
/**
 * **DBCS の対を画面全体で先に決める。**
 *
 * DBCS 区間に入る道は **3 本**ある（x3270 の `enum dbcs_why` と同じ切り口）:
 *
 * 1. **`SO` 〜 `SI`** —— 普通の欄の中に DBCS の小区間を作る
 * 2. **DBCS 欄** —— `SFE` の文字セット属性（`0xf8`）で**欄まるごと**。SO/SI は使わない
 * 3. **`SA` の文字セット属性** —— 文字の並びだけを DBCS にする
 *
 * どの入り口でも、**対の左右は区間の先頭からの偶奇**で決まる。行では決まらない——
 * だから **DBCS 1 文字が行末で割れる**（左半分が 80 桁目、右半分が次行 1 桁目）。
 * s3270 は割れても正しく描く（実測）ので、こちらも行ではなく通し番号で数える。
 *
 * 対にならなかった左半分（**dead position**）は文字を持たない扱いにする。
 */
export declare function dbcsStates(screen: Screen3270, dbcs: boolean): Uint8Array;
/**
 * **書き込みの後始末**（x3270 が `ctlr_dbcs_postprocess` の中でバッファを書き換えるのと同じ）。
 *
 * - **DBCS として成立しない対**は 2 桁とも空白（0x40）にする
 * - **相方の来なかった左半分**は NUL にする
 *
 * バッファを書き換えるのは、**ホストへ送り返すバイトに効く**ため。
 * DBCS 欄の余りは NUL ではなく**空白として送られる**（s3270 実測）。
 * 表示だけの都合なら snapshot 側で済むが、それでは送信バイトが合わない。
 */
export declare function normalizeDbcs(screen: Screen3270): void;
//# sourceMappingURL=dbcs.d.ts.map