import { type OCell } from "./oFieldCells.js";
/** 鎖の中の位置（区間の番号と、その区間のセルの桁。どちらも 0 起点） */
export interface ChainPos {
    seg: number;
    c: number;
}
/**
 * 鎖の操作の結果（`OResult` の鎖版）。`segs` は区間ごとのセル。`warn` は操作は行ったがエラーも出す場合（単独の SO/SI の Delete は 0065 を出したうえで詰め直しを回す）——
 * 呼び出し側は値を反映したうえでその理由を操作員メッセージにする
 */
export type ChainResult = {
    segs: OCell[][];
    cursor: ChainPos;
    warn?: 0x65;
} | {
    error: 0x05 | 0x12 | 0x65;
} | {
    noop: true;
};
/**
 * **挿入で 1 字**（ACS `insertChar` の操作列 → `processCharWithDBCSOpenContField`）。操作列は継続でない O 欄の挿入の表と同じ:
 * 全角は 半角の上 SO 字 SI・SO の上 SO 字・SI の上と並びの中 字、半角は 半角と SO の上 字・SI の上 SI 字・並びの中 SI 字 SO。表に無い位置と、収まらないときは 0012。
 * 継続でない O 欄と違い、区間の最後のセルでも入る（ACS の継続した O 欄は余地だけを見る）
 */
export declare function chainInsert(segs: readonly (readonly OCell[])[], pos: ChainPos, ch: string): ChainResult;
/**
 * **上書きで 1 字**（ACS `inputChar`）。区間の中は継続でない O 欄の表どおり。区間の終わりで足りない（継続でない O 欄なら 0005・0065 の行）とき、
 * 次の区間があればカーソルの次から区間の終わりを死んだ桁にして（カーソルのセルはそのまま）次の区間の頭で打ち直す。詰め直しはしない
 */
export declare function chainOverwrite(segs: readonly (readonly OCell[])[], pos: ChainPos, ch: string): ChainResult;
/**
 * **Delete**（ACS `processDeleteChar` → `deleteCharInContField`）。消す桁数 k は SO+SI・SI+SO・全角・死んだ桁が 2、単独の SO/SI は 0065、ほかは 1
 * （次のセルは区間の中だけを見る——区間の最後の SO/SI の次は属性）。区間ごとに k 左へ詰め、**区間の最後の k 桁は次の区間の頭の k 桁**
 * （カーソルが区間の最後の k 桁の中でもそう書く——ACS の詰め方のまま）、最終区間の最後の k 桁は空き。そのあと操作無しの詰め直し（収まらなければ詰めたまま）。
 * 単独の SO/SI（0065）は**詰めずにエラーを出すが、詰め直しは回る**（実機の ACS のコア: `scripts/acs-probe/cont-o-lone-shift.txt` の D1〜D8——
 * 死んだ桁が無ければ値は同じだが欄は MDT のまま送られ、死んだ桁があれば捨てられて SI と SO の間が繋がる。カーソルは動かない）
 */
export declare function chainDelete(segs: readonly (readonly OCell[])[], pos: ChainPos): ChainResult;
/**
 * **Backspace**（ACS `processBackspace`）。カーソルが区間の頭（2 つ目以降の区間）なら、前の区間の最後のセルを消す（そのセルが何でも）。
 * ほかは継続でない O 欄と同じ対象の桁（`backspaceTarget`）。鎖の頭は 0005。消した桁にカーソルを置く
 */
export declare function chainBackspace(segs: readonly (readonly OCell[])[], pos: ChainPos): ChainResult;
/**
 * **貼り付け**（ACS `ECLPS.pasteLineWrap`）。貼った字は 1 字ずつの打鍵と同じに鎖の操作を通し（上書き・挿入とも）、**カーソルが最初の区間を出た字を置いたところで止まる**——
 * 実機の ACS のコア（`scripts/acs-probe/cont-o-paste.txt`）で、全角 8 字は最初の区間の 3 字で、半角 16 字は 8 字で止まり、
 * 全角が区間の残りに入らないとき（P3）はその字を次の区間の頭へ置いてから止まった。途中の字がエラー（0005・0012・0065）で止まればそこまでが入る。
 * カーソルは動かさない（ACS の貼り付けは開始位置を引数に取り、カーソルを動かさない）ので、返す `cursor` は貼る前の位置
 */
export declare function chainPaste(segs: readonly (readonly OCell[])[], pos: ChainPos, chars: readonly string[], insert: boolean): {
    segs: OCell[][];
    cursor: ChainPos;
    placed: number;
    error?: 0x05 | 0x12 | 0x65;
};
//# sourceMappingURL=oChainCells.d.ts.map