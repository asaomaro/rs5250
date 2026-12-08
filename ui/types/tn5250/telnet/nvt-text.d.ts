/** 桁の位置（0 起点の画面の通し番号）。受信をまたいで持つ */
export interface NvtCursor {
    pos: number;
}
/**
 * 受信 1 回ぶんのテキストを WTD のデータストリーム（`ESC 0x11 …`）にする。`cursor.pos` は書いた後の位置へ進める。
 * 位置は Java の整数と同じ扱い（負の剰余を保つ）——BS が先頭で 1 つ戻ると 1 行目の 0 桁（SBA 1,0）になり、ACS と同じバイトを出す
 */
export declare function nvtTextToWtd(input: Uint8Array, cursor: NvtCursor, cols: number, rows: number): Uint8Array;
//# sourceMappingURL=nvt-text.d.ts.map