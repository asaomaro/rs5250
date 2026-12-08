import type { Field } from "../screen/types.js";
/** フィールドの表示スライス（1 行ぶんの矩形）。 */
export interface FieldSlice {
    row: number;
    col: number;
    /** この行に表示する桁数 */
    width: number;
    /** フィールド先頭からの論理オフセット */
    offset: number;
}
/**
 * フィールドを行ごとの表示スライスへ分解する。
 *
 * 5250 のフィールドは画面バッファ上の連続領域なので、行末を超える分は次行の 1 桁目へ折り返す
 * （例: コマンド行 (20,7) len=153 は row20 col7 から 74 桁＋row21 col1 から 79 桁）。
 * 編集モデルはこの全スライスを 1 つの論理フィールドとして扱い、表示だけを行ごとに割る。
 *
 * DBCS 欄でも単位は同じ「表示桁」。列ビュー（SO/SI=1 桁・全角=2 桁）の桁数はバイト長と一致する
 * ため、桁で割ればそのままバイト境界になる。全角が境界に割れないようにするのは alignDbcsWrap の役目。
 */
export declare function fieldSlices(f: Field, cols: number, rows: number): FieldSlice[];
/** 折返し位置（欄先頭からの表示桁）。DBCS の桁揃え（alignDbcsWrap）へ渡す境界。 */
export declare function wrapBounds(f: Field, cols: number, rows: number): number[];
/** 編集モデルが扱う論理桁数（全スライスの合計）。画面に収まらない分は落とす。 */
export declare function fieldSpan(f: Field, cols: number, rows: number): number;
/** 論理オフセット → 画面位置。span を超える位置は末尾の直後（欄の右端境界）を返す。 */
export declare function posOfOffset(f: Field, offset: number, cols: number, rows: number): {
    row: number;
    col: number;
};
/** 画面位置 → 論理オフセット（フィールド外なら undefined）。 */
export declare function offsetOfPos(f: Field, row: number, col: number, cols: number, rows: number): number | undefined;
//# sourceMappingURL=fieldSlices.d.ts.map