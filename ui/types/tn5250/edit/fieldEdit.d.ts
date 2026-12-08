export interface EditState {
    /** 現在値（末尾空白は含みうる。表示・送信時に整形） */
    chars: string[];
    /** フィールド内カーソル位置（0..fieldLength-1） */
    cursor: number;
    /** true=挿入モード / false=上書きモード（5250 既定は上書き） */
    insertMode: boolean;
    /** 消して詰めたあとの空きの桁の字。既定は空白。語送りの欄は NUL（U+0000。空きと実空白を区別する。`wordWrap.ts`） */
    pad?: string;
}
export declare function initEdit(value: string, fieldLength: number, cursor?: number): EditState;
/** value 文字列（末尾空白を保持したまま）を返す */
export declare function editValue(state: EditState): string;
/** 印字文字を入力する（上書き既定 / 挿入モード）。フィールド長でクランプ */
export declare function typeChar(state: EditState, ch: string): EditState;
/**
 * **挿入モードで 1 文字入れる**（ACS `PS5250.insertChar` → `reserveRoomForInsert`。`20260921-insert-no-room`）。
 *
 * 余地が無ければ `undefined`（呼び出し側がエラー 0012 を出し、値を変えない）。余地の数え方は ACS と同じ:
 * - カーソルが欄の**最終桁**（`chars.length - 1`）以上なら、その桁が空白でも余地なし
 * - そうでなければ `lastTypeable`（符号付き数値は符号桁の手前）からカーソルまで、**末尾に続く空白**だけを数える。
 *   途中の空白は数えない（実機: 途中に空白があっても末尾が埋まっていればエラー。research F3 の I4）
 *
 * 余地があればカーソル位置へ入れ、`lastTypeable` の空白を 1 つ落とす——**それより後ろ（符号桁）は動かない**。
 * 以前は splice のあと欄の長さで切り詰めており、末尾の字が黙って消え、符号付き数値欄では符号桁まで押し出して値が化けた。
 */
export declare function insertChar(state: EditState, ch: string, lastTypeable: number): EditState | undefined;
/** 5250 流バックスペース: カーソルを左へ、その位置以降を左詰め（破壊的） */
export declare function backspace(state: EditState): EditState;
/** Delete: カーソル位置を削除し以降を左詰め */
export declare function del(state: EditState): EditState;
/**
 * **Delete Word（ACS の既定 `C127`＝Ctrl+Delete の `[deleteword]`）が消す長さ**（ACS `PS5250.processDeleteWord` → `getDeleteCharacters`。
 * 実機の ACS のコアで測った。`scripts/acs-probe/delete-word.txt`。`20260921-delete-word`）:
 * - カーソルの字が**空白**なら 1 字（空白が続いても 1 字ずつ）。**全角**も 1 字ずつ（数えは全角・SO/SI に当たると止まる）
 * - 半角の語（空白・全角・欄の終わりまで）の**頭**にいれば、語＋**続く空白**。頭は、直前が空白・全角・欄の先頭のとき
 *   （全角の直後の半角も頭。実機: `あいAA BB` の最初の `A` で `BB` だけが残る）
 * - 語の**途中**なら、カーソルから語の終わりまで（続く空白は残す）。記号（`,` など）は語の一部で、空白だけが区切り
 * 欄の終わりを越えない。カーソルが末尾の後ろなら 0。`isWide` は全角か（DBCS 欄の論理値。既定は全角なし）
 */
export declare function deleteWordLength(chars: readonly string[], cursor: number, isWide?: (ch: string) => boolean): number;
/** Delete Word（SBCS の欄）: `deleteWordLength` の分を削り、後ろを左へ詰めて欄の長さを保つ（`del` と同じ形）。カーソルは動かさない */
export declare function deleteWord(state: EditState): EditState;
export declare function moveCursor(state: EditState, delta: number): EditState;
export declare function home(state: EditState): EditState;
/**
 * End: 末尾の非空白の次（入力継続位置）へ。**最後の桁まで埋まっていれば最後の桁**（その文字の上）。
 * ~~満杯欄なら末尾（len）に到達する~~ → ACS `Field5250.getEndPosition`（`PS5250.processEndField` が使う）は
 * 欄の終わりから非空白を探し、見つけた桁が最後の桁ならそこを、そうでなければ次の桁を返す（`20260921-acs-default-keys`）
 */
export declare function end(state: EditState, from?: number, isPad?: (c: string) => boolean): EditState;
/**
 * **継続欄（区切りの鎖）の End の行き先**（合成バッファの位置）。ACS `FFT5250.getEndPositionOfContField`: 最後の区切りから遡り、
 * 入力のある最初の区切りの中で「入力の直後。区切りの最後の桁まで埋まっていればその桁」。どの区切りにも入力が無ければ先頭の区切りの先頭
 */
export declare function continuedEnd(chars: readonly string[], lens: readonly number[]): number;
export declare function toggleInsert(state: EditState): EditState;
/** 欄の ADJUST 指定（core の `Field` から必要な分だけ受け取る） */
export interface AdjustSpec {
    adjust?: "right-zero" | "right-blank" | "mandatory-fill";
    signedNumeric?: boolean;
    /** 数値専用（FFW シフト 0x0300。DDS の Y・M）。Field− で最終桁のゾーンを D にする（`fieldSign`） */
    numericOnly?: boolean;
}
/** Erase EOF: カーソル位置から欄末尾までを空白にする。カーソルは動かさない */
export declare function eraseToEnd(state: EditState): EditState;
/**
 * 右寄せ（ACS `PS5250.performRightAdjustFill`）。**空きは「欄の末尾から続く NUL の数」だけ**で、それ以外の空白（打った空白・ホストが入れた空白）は
 * **内容として一緒に右へ動く**。当 PJ は NUL を持たないので、**Field Exit が消したばかりのカーソル以降（符号付き数値は符号桁の手前まで）を空きとして数える**
 * （呼び出し側が先に `eraseToEnd` する前提）。実機の ACS のコアで確かめた（`scripts/acs-probe/empty-adjust-field-exit.txt`）:
 *  - 何も打たずに欄の先頭で Field Exit → 全桁が埋め字（`CHECK(RZ)` は `000000`。ホストが受け取った値も `000000`）
 *  - 空の欄の 5 桁目で → `00    `・2 桁目で → `00000 `（手前の空白は内容として右へ動き、消えた桁数ぶんだけ左が埋め字になる）
 *  - `1` と空白を 1 つ打って → `00001 `（打った空白は空きとして捨てられず、`1` と一緒に動く）
 * ~~GNU tn5250 `tn5250_display_shift_right` の移植（先頭の空白を fill に置換・末尾が空白の間 1 桁ずつずらす）~~ は ACS と違い、空の欄では何もせず
 * （原典に「無限ループになるので」とある。ACS にその分岐は無い）、打った末尾の空白を空きとして捨て、先頭の空白を埋め字へ替えていた
 * （`20260921-signed-rz-fill` の節目 11 の独立点検 B-S6）
 *
 * 満杯まで打った直後（`exitedBase` がカーソルを最終桁の後ろへ置く）は空きが 0 で、何も動かない（ACS は NUL が無ければ何もしない）。
 * `keepLastPosition` は符号付き数値欄用（最終桁＝符号桁を動かさず、空きの数にも入れない）。
 * 未確認: ホストが NUL で埋めた欄（画面消去のあとに欄だけ立てた画面など）は、ACS では手前も空きに数えるが、当 PJ は NUL と空白を区別しない
 */
export declare function rightAdjust(state: EditState, fill: string, opts?: {
    keepLastPosition?: boolean;
}): EditState;
/**
 * FFW の指定どおりに右寄せする。
 *
 * **符号付き数値は符号桁（最終桁）を動かさず、既定の埋め字は空白**——ここまでは tn5250 と同じだが、**RZ・RB の指定はそのあとで埋め字を上書きする**
 * （ACS `PS5250.performRightAdjustFill`: 符号付き数値なら埋め字を空白・右端を符号桁の 1 つ手前にしたうえで、RB なら空白、RZ なら `'0'` にする）。
 * 実機の ACS のコアで `CHECK(RZ) 6 0`（符号付き＋RZ）に `12` と打って Field− すると `000012-`、素の `6 0` は `    34-`（`scripts/acs-probe/field-minus-numeric-only.txt`）。
 * ~~signed-num を ADJUST 指定より先に見る（tn5250 は signed-num の `mand_fill_type` を無条件で `RIGHT_BLANK` へ差し替える）~~ は ACS と違い、
 * RZ の数値欄が `    12-` になっていた（`20260921-signed-rz-fill`）。実機の DDS 数値欄は `6 0` も `6S 0` も signed-num で来るので、
 * 調整の指定が無いときの空白右寄せは残る（無いと数値欄で Field Exit が何もしない）。
 *
 * `mandatory-fill`（0x0007）は**右寄せではない**（「全桁を埋めよ」の検証指定）。両参照実装とも桁を動かさないので、ここでも動かさない
 * （符号付き数値のときだけ、既定の空白右寄せが掛かる）。
 */
export declare function applyAdjust(state: EditState, field: AdjustSpec): EditState;
/**
 * Field Exit: ①カーソル以降を欄末尾まで消去 ②ADJUST を適用。
 * MDT を立てることと次の欄へ移ることは呼び出し側（`ScreenGrid`）の担当。
 */
export declare function fieldExit(state: EditState, field: AdjustSpec): EditState;
/**
 * Field− / Field+: Field Exit と同じ整形をしたうえで、**符号桁（最終桁）に符号を確定する**。
 *
 * **符号付き数値欄**は、ワイヤ上 `桁数 + 1` バイトで最終桁が符号桁（空白 = 正 / `-` = 負）。送信時に core が符号桁を落として
 * 最終桁のゾーンを 0xD にする（`read-response.ts`）。
 *
 * ~~符号付き数値でない欄では Field Exit と同じにする（実機の数値入力欄はすべて signed-num で num-only の符号処理を確かめられない。
 * 確かめられないものは実装しない側へ倒す）~~ → **数値専用（0x0300）の欄の Field− は、最終桁のバイトのゾーンを D にする**
 * （下のコメント。`20260921-field-minus-zone-d`。実機の ACS のコアで測った）。それ以外の欄（英数字など）の Field− はエラー 0022（呼び出し側）で、
 * Field+ は Field Exit と同じ。
 */
export declare function fieldSign(state: EditState, field: AdjustSpec, negative: boolean): EditState;
/**
 * Dup: カーソルから**欄末尾まで**を Dup 文字（EBCDIC `0x1C`）で埋める。
 *
 * `0x1C` は表示できる文字ではないので、生バイトを運ぶセンチネルで持つ
 * （`read-response.ts` がセンチネルを生バイト 1 つとして書き出す）。
 * 実機で 6 桁ぶん送ってアプリが `x'1C1C1C1C1C1C'` として受け取ることを確認済み。
 *
 * 呼び出し側が `DUP_ENABLE` を確かめてから呼ぶ（原典 `display.c:1795-1835`）。
 */
export declare const DUP_BYTE = 28;
export declare function dupFill(state: EditState, dupChar: string, bytesOf?: (ch: string) => number): EditState;
/** paste: 複数文字を現在モードで順に入力（超過は切り詰め） */
export declare function paste(state: EditState, text: string): EditState;
//# sourceMappingURL=fieldEdit.d.ts.map