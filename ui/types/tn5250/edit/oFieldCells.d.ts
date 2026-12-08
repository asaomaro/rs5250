export type OCellKind = "sb" | "so" | "si" | "lead" | "tail";
/**
 * 1 桁ぶんのセル。`sb` の空きは半角空白（ACS の NUL と同じに扱う）。`lead` が全角の字を持ち、`tail` は空。
 * `dead` は継続した O 欄の死んだ桁（`sb` の空き。`DEAD_MARK`）——種類は半角なので、継続でない O 欄の表では空きの半角と同じに見える（ACS も DBCSPlane 8 は S に分類する）
 */
export interface OCell {
    k: OCellKind;
    ch: string;
    dead?: true;
    /**
     * **空きの桁（NUL。ホストが何も書かなかった桁・消して空にした桁）**。ACS は空き（0x00）と空白（0x40）を区別し、詰め直しでは空白を**中身**として押し出し、
     * READ MDT ALT は途中の空きを 00 のまま送り、末尾の空白は送る（実機の ACS のコア `scripts/acs-probe/cont-o-paste.txt` の P4・P7・P8、`space-typed.txt`）。
     * 継続した O 欄の鎖は `20260930-cont-o-nul`、継続でない O 欄は `20260930-nul-typed-space` で持たせた。値の文字は U+0000（`fromCells`）
     */
    nul?: true;
}
/** 空きの桁（NUL）のセル */
export declare const nulCell: () => OCell;
/** 操作の結果。`cursor` はセルの桁（0 起点）。`error` は ACS のエラー（0x05・0x12・0x65）。`noop` は黙って何もしない */
export type OResult = {
    cells: OCell[];
    cursor: number;
} | {
    error: 0x05 | 0x12 | 0x65;
} | {
    noop: true;
};
/**
 * 編集の値をセルへ展開する。印があればその位置を SO/SI とし（明示の並び）、無ければ全角の連なりを SO…SI で挟む（暗黙の並び——印を持たない古い値）。
 * 桁が `length` に満たなければ空きで埋め、越えれば切る
 */
export declare function toCells(chars: readonly string[], length: number): OCell[];
/**
 * セルを編集の値へ戻す。SO/SI は印に、全角は前半の字（後半は捨てる）。**前半・後半の組が崩れたセル**（挿入の押し出しで全角空白の組が割れたときなど。
 * ACS の原典どおりの結果）は空きにする——字として表せないため（ACS は割れたままのバイトを持つ。差として記録）
 */
export declare function fromCells(cells: readonly OCell[]): string[];
/**
 * 編集の値の要素 `index` のセルの桁（全角は前半の桁。要素の数なら値の終わり）。印は 1 桁、全角は 2 桁。
 * **印の無い値（暗黙の並び）では、`toCells` が足す SO/SI の桁も数える**——並びの最初の全角は SO の次、並びの直後の半角は SI の次。
 * 値の終わりで並びが閉じていなければ、終わりは SI の桁（`dbcsViewLayout` の末尾のキャレットが SI の手前に止まるのと同じ）
 */
export declare function cellOfEntry(chars: readonly string[], index: number): number;
/** セルの桁 `col` を含む要素の添字（全角の後半は前半の要素へ。欄の終わりは要素の数） */
export declare function entryOfCell(chars: readonly string[], col: number): number;
/**
 * 挿入の表で見るセルの種類（ACS `insertChar` の判定の順: 半角 → SO → SI → 並びの中の全角）。どれでもない（並びの外の全角・欄の外）は `undefined`。
 * 継続した O 欄の挿入（`oChainCells.ts`）も同じ表を使う
 */
export declare function insertClassOf(cells: readonly OCell[], c: number): "S" | "O" | "I" | "D" | undefined;
/**
 * **上書きで 1 字**（ACS `PS5250.inputChar` の O 欄の枝。research F2）。`c` はカーソルのセル
 */
export declare function overwrite(cells: readonly OCell[], c: number, ch: string): OResult;
/**
 * **挿入で 1 字**（ACS `PS5250.insertChar` の表と `reserveRoomForInsert`。research F3）。
 * 全角は半角の上で SO 字 SI（4 桁）、SO の上で SO の直後（2 桁）、SI の上・並びの中で字の前（2 桁）。半角は半角・SO の上で 1 桁、SI の上で SI の後ろ（1 桁・進み 2）、
 * 並びの中で SI 字 SO（3 桁）。カーソルが最終のセルなら・空きが足りなければ 0012（`allowLastCell` は選択の置き換え——最終のセルの判定だけ外す）
 */
export declare function insert(cells: readonly OCell[], c: number, ch: string, opts?: {
    allowLastCell?: boolean;
}): OResult;
/**
 * **Delete**（ACS `processDeleteChar`。research F4）: SO+SI・SI+SO は 2 桁、単独の SO・SI は 0065、全角は 2 桁、半角は 1 桁を消し、後ろを詰めて末尾を空きにする。
 * 全角の並びの最後の字を消しても SO/SI は残る（空の組）
 */
export declare function del(cells: readonly OCell[], c: number): OResult;
/**
 * **Backspace**（ACS `processBackspace`。research F4）: 直前が全角なら 2 桁、今と直前が SO/SI なら直前から、直前が SO/SI で 2 つ前も SO/SI ならその組、
 * 直前が単独の SO/SI なら 0065。欄の先頭は 0005（呼び出し側が先に止める——`backspace-dbcs-field-start.txt` の実測）
 */
export declare function backspace(cells: readonly OCell[], c: number): OResult;
/** Backspace が消す桁（`backspace` の判定だけ。継続した O 欄は区間の頭だけ別の規則なので、区間の中はこれを使う——`oChainCells.ts`） */
export declare function backspaceTarget(cells: readonly OCell[], c: number): number | {
    error: 0x05 | 0x65;
};
/**
 * **Erase EOF・Field Exit・Field+ の消去**（ACS `eraseToEOF_Work`。research F5）: カーソルから欄の終わりを空きにし、カーソルが SI の上か並びの中なら、
 * カーソルの桁に SI を置いて並びを閉じる（SO の上からなら並びごと消える）
 */
export declare function eraseToEnd(cells: readonly OCell[], c: number, fill?: OCell): OCell[];
//# sourceMappingURL=oFieldCells.d.ts.map