import type { Field } from "../screen/types.js";
import { isFullWidth, isCertainWideGlyph } from "@ts5250/base";
/**
 * 文字がフィールドの型で受理されるか（web 入力時の拒否。core の validateFieldContent と整合）。
 * 数値型は数字・符号・小数点、A 型（SBCS）は非全角、J 型（`only`）・`pure` は全角のみ。
 * コードページ許容文字の厳密判定は core（送信時）で行い、ここは型ベースの一次フィルタ。
 */
export declare function acceptsChar(field: Field, ch: string, session?: SessionKind): boolean;
/**
 * セッションの種類。**SBCS だけのセッション（37 など）には DBCS の文字が無い**ので、East Asian Width の Ambiguous
 * （`é` `ü` `ß` `ø` ほか）を全角と見なして弾かない（ACS `PS5250.inputChar` は DBCS のセッションでなければ幅も文字の可否も見ずに置く。
 * `20260921-monocase-non-ascii`。実機の ACS のコアで `aéñøüµß` がコマンド行にそのまま入った）。
 * 省略時は DBCS のセッションと同じ扱い（Ambiguous も全角。DBCS の表から Ambiguous の字が出てくるため）
 */
export interface SessionKind {
    sbcsOnly?: boolean;
    /**
     * 930 の「Katakana」（290）を選んでいるセッションか（`20260922-katakana-variant-setting`・
     * `20260922-katakana-selector-merge`。5026 は対象外）。
     * 真のときだけ `isKatakana290InvalidChar` の 8 記号を弾く。既定・`"katakana-ex"` は弾かない
     */
    katakanaRestricted?: boolean;
}
/**
 * 弾く理由。**メッセージを出すには「なぜ弾いたか」が要る**ため、真偽値ではなく理由を返す。
 * 判定はここ 1 か所に置き、`acceptsChar` はこれに委譲する
 * （同じ事実の導出元を 2 つ持たない）。
 */
export type RejectReason = "numeric" | "alphanumeric" | "dbcs-required" | "alpha-only" | "kbd-inhibited" | "sign-position" | "katakana-invalid";
export declare function rejectReason(field: Field, ch: string, session?: SessionKind): RejectReason | undefined;
/**
 * 5250 送信時のバイト長を見積もる（core codec.encode と整合）。
 * SBCS=1 バイト。DBCS 連続ランは SO(0x0E)+2×N+SI(0x0F)＝SO/SI を 1 ペア共有。
 * フィールド長（`field.length`）は SO/SI・DBCS 2 バイトを含むバイト予算なので、
 * 桁数上限の判定はこの見積り長で行う（JS 文字数では DBCS を過小評価してしまう）。
 * `noShift` は SO/SI を持たない欄（純 DBCS の G）。
 */
export declare function dbcsByteLength(value: string, session?: SessionKind, noShift?: boolean): number;
/**
 * **DBCS の桁・SO/SI 計算で「全角」とみなすか。**
 *
 * `isFullWidth` は私用領域（U+E000–F8FF）を**外字＝全角**として含む。これは本物の外字には
 * 正しいが、**センチネル（U+E000–E0FF）も私用領域に居る**ため、そのまま渡すと
 * 1 バイトを運ぶだけの印が全角文字として扱われ、SO/SI で囲まれ桁もずれる。
 *
 * センチネルは「1 バイト・1 桁・表示は空白」。列ビュー・送信バイト長・桁送りの
 * すべてでこの判定を使い、**私用領域の罠を 1 箇所に閉じ込める**
 * （同じ取り違えを 3 度繰り返したため。displayCols / dbcsByteLength / 列ビュー）。
 */
export declare function isWideForDbcs(ch: string): boolean;
/**
 * **明示の SO / SI の印**（O 欄の編集の値。`20260928-o-field-cells`）。ACS の O 欄は SO・SI をセルとして持ち、全角の並びが空になっても残す・
 * 挿入で並びを分ける（`PS5250.insertChar` / `processDeleteChar`）。論理値から SO/SI を付け直す形ではその状態を表せないので、O 欄の編集の値は
 * SO・SI を生バイトのセンチネル（0x0E・0x0F）として並びの中に持つ。**値に印が 1 つでもあれば明示の並び**として扱い、暗黙の SO/SI を足さない
 * （`dbcsByteLength`・`dbcsViewLayout`・`columnView`、コアの送信の `writeValue` が同じ規則）
 */
export declare const SO_MARK: string;
export declare const SI_MARK: string;
export declare const isShiftMark: (ch: string) => boolean;
/**
 * **死んだ桁の印**（継続した O 欄。`20260928-cont-o-cells`）。ACS は継続した O 欄の詰め直しで、並びを次の区間へ送った残りや SI の後ろの 1 桁を
 * 「死んだ桁」（DBCSPlane 8・バイトは NUL）にし、次の詰め直しでその桁を捨てる（`PS5250.checkWordsFitDBCSOpenContField`・`processCharWithDBCSOpenContField`）。
 * 空きの NUL（捨てない）と区別するため、値の中で生バイト 0x00 のセンチネルとして持つ。表示は空白 1 桁、送信は NUL（core の `setFieldCells`）
 */
export declare const DEAD_MARK: string;
export declare const isDeadMark: (ch: string) => boolean;
/** 値が明示の並び（SO/SI・死んだ桁の印を含む）か。死んだ桁は半角だけの区間の後ろにも残るので、それだけでも明示の並び */
export declare const hasShiftMarks: (value: string | readonly string[]) => boolean;
/**
 * **全角 1 桁ぶんの空き（NUL の組）**。J・G・全角の E は空きが DBCS の桁（ACS は NUL の組で持つ）で、打った全角空白（U+3000＝中身）と値の文字で区別するために専用の文字を使う。
 * U+3164（ハングルのフィラー）は全角幅で入力に現れない。見えるのは全角空白（`viewChar`）、ホストへは NUL の組（`jeExplicit`）。`20260930-wide-nul`
 */
export declare const WIDE_NUL = "\u3164";
/** 列ビューに出す 1 文字。センチネルは**空白 1 桁**にする（制御コードを見せない） */
export declare function viewChar(ch: string): string;
/**
 * 純論理値（SBCS＋DBCS、SO/SI 無し）を「列ビュー」表示文字列へ変換する。
 * DBCS 連続ランの前に SO、後ろに SI を**半角スペース 1 個**として挿入する（ホスト表示と同じ桁配置）。
 * 例: "ABC あDEF" → "ABC  あ DEF"（あ の前に SO、後ろに SI のスペース）。
 * これは表示専用。送信値は純論理値のまま（codec が本物の SO/SI を付与）。
 */
export declare function columnView(logical: string, soMark?: string, siMark?: string): string;
/** DBCS 列ビューのレイアウト（view 文字列と桁⇔view の各種マッピング）。 */
export interface DbcsViewLayout {
    view: string;
    /** 論理カーソル lc（0..len）→ 列ビュー内の caret 位置 */
    caretOf: (lc: number) => number;
    /** 列ビューの caret 位置 → 最も近い論理カーソル（暗黙の並びでは SO/SI はスキップ。明示の並び〔O 欄〕は印も論理の要素なので止まる） */
    logicalOf: (viewCaret: number) => number;
    /** 列ビューの caret 位置 → その位置**以降**の最初の論理カーソル（SO/SI はスキップ）。
     *  logicalOf（最近傍スナップ）は SI 桁で左右が同点になり左へ倒れるため、
     *  「指定した桁から入力を始めたい」用途ではこちらを使う。 */
    logicalAfter: (viewCaret: number) => number;
    /** caret 位置より前の表示桁数（DBCS=2 桁） */
    columnsBefore: (viewCaret: number) => number;
    /** 表示桁 → その桁を含む文字の view インデックス（全角の後半桁は前半へ丸める） */
    viewAtColumn: (col: number) => number;
    /** 桁範囲 [startCol, endCol) を 1 行として描画するときの view 範囲（境界にまたがる全角の扱い込み） */
    sliceRange: (startCol: number, endCol: number) => DbcsSliceRange;
    /** 列ビュー全体の表示桁数（＝送信バイト長。SO/SI=1・全角=2） */
    columns: number;
}
/**
 * DBCS 欄の編集用レイアウト。純論理値から列ビュー文字列と、論理カーソル⇔列ビュー caret の
 * 相互マッピングを作る。SO/SI は半角スペースとして列ビューに入るが、caret は論理境界にしか
 * 止まらない（＝カーソル移動時に SO/SI をスキップする）。**明示の並び（O 欄の印入りの値）は印が論理の要素なので、caret は SO/SI の桁にも止まる**
 * （ACS の O 欄と同じ。`20260928-o-field-cells`）。
 */
export declare function dbcsViewLayout(logical: string, soMark?: string, siMark?: string): DbcsViewLayout;
/**
 * **すでに組み上がった列ビュー文字列**から桁レイアウトを作る（休止表示専用）。
 * dbcsViewLayout が純論理値から SO/SI を再構成するのと違い、こちらは view をそのまま使うので、
 * SO/SI の空（{}）や不整合（{ だけ・} だけ）をセル由来のまま忠実に描ける。
 * caret 系（logicalOf 等）は休止表示では使わないため identity のスタブ（呼ばれない前提）。
 */
export declare function columnViewLayout(view: string): DbcsViewLayout;
/**
 * 全角が行の折返し境界をまたぐとき、それを「前スライスの末尾」「次スライスの先頭」へどう割るか。
 *
 * 5250 のフィールドは画面バッファ上の連続バイト領域で、1 桁 = 1 バイト。全角の 2 バイトが
 * 行末と次行頭に落ちることは実際に起こり、ACS はそのグリフを左右に割って描画する
 * （＝桁揃えのスペースは入れない＝欄の容量は減らない）。ここもその桁割りに合わせる。
 *
 * <input> ではグリフを半分に割れないため、またぐ文字は前スライスの末尾に置いて input 幅で
 * クリップし（左半分が行末に見える）、次スライスは 1 桁ぶんの空白で始める。
 *
 * @param from   このスライスの先頭桁に対応する view インデックス（viewAtColumn の結果）
 * @param to     次スライスの先頭桁に対応する view インデックス
 */
export interface DbcsSliceRange {
    /** 実際に描画する view の開始インデックス */
    from: number;
    /** 実際に描画する view の終了インデックス（排他） */
    to: number;
    /** 先頭に空白 1 桁を置くか（＝前スライスからまたいで来た全角の後半桁） */
    leadBlank: boolean;
}
/**
 * 全角判定は **core に一本化**した（`packages/tn5250/src/text/east-asian-width.ts`）。
 * 桁を数える側と描く側で表が分かれると必ずどちらかがずれるため、配布 HTML の
 * レンダラー（`spool-html.ts`）と同じ判定を使う。ここは従来どおりの名前で再輸出するだけ。
 */
export { isFullWidth, isCertainWideGlyph };
/**
 * **符号付き数値欄の符号桁（最終桁）は打鍵で埋めない。**
 *
 * 5250 の符号付き数値欄はワイヤ上 `桁数 + 1` バイトで、最終桁は符号（空白 = 正 / `-` = 負）。
 * 送信時に core が符号桁を落とすため（`read-response.ts` の `signedNumericValue`）、
 * ここを数字で埋められると**画面に見えている桁がホストへ届かない**——
 * 実機 `TESTLIB/AUDPGM` の `SGN`（`6S 0`・欄長 7）で `1234567` と打って
 * ホスト側が `123456` を受け取ることを確認した。
 *
 * 符号は `-` / `+` キー（Field− / Field+）で入れる——そちらは打鍵経路の手前で拾う。
 * 原典も符号桁では符号キー以外を弾く（GNU tn5250 `display.c` の signed-num 分岐）。
 *
 * `cursor` は欄内の位置、`visLen` は画面上の桁数（`fieldSpan`）。
 */
export declare function isSignPosition(field: Field, cursor: number, visLen: number): boolean;
//# sourceMappingURL=fieldValidate.d.ts.map