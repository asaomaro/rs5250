/**
 * 画面の走査——**桁位置・欄・文字列検索**。純関数だけ（Node API に依存しない）。
 *
 * ## なぜここに置くか
 *
 * これまで `packages/server/src/hllapi-ps.ts` に閉じていて、**HLLAPI からしか使えなかった**。
 * スクリプトも MCP も同じことをしたい（画面から欄を見つける）ので、共有できる高さへ移す。
 *
 * `hllapi-ps.ts` はここを再輸出する。**CP932 のバイト列を扱う部分だけ**があちらに残る
 * （HLLAPI は 1 位置 = 1 バイトを要求するので、検索もバイトで比べる必要がある）。
 *
 * ## 位置は 1 起点の通し番号
 *
 * `(row-1) * cols + col`。HLLAPI の PS 位置と同じ数え方で、CP932 では 1 桁 = 1 バイトなので
 * バイト位置とも一致する。
 */
import type { Field, ScreenSnapshot } from "./types.js";
/** 画面の大きさ（`ScreenSnapshot` の一部だけを使う） */
export interface ScreenSize {
    rows: number;
    cols: number;
}
/** その画面の桁数（1 起点の通し番号の上限） */
export declare function screenLength(size: ScreenSize): number;
/**
 * 1 起点の通し番号 → 行桁（どちらも 1 起点）。
 * **範囲外は `undefined`**——呼び出し側が意味づけする。
 */
export declare function posToRowCol(pos: number, size: ScreenSize): {
    row: number;
    col: number;
} | undefined;
/** 行桁（1 起点）→ 1 起点の通し番号。**範囲外は `undefined`** */
export declare function rowColToPos(row: number, col: number, size: ScreenSize): number | undefined;
/** その位置を含む欄。無ければ `undefined` */
export declare function fieldAt(snapshot: ScreenSnapshot, pos: number): Field | undefined;
/** 欄の先頭位置（1 起点）。求まらなければ `undefined` */
export declare function fieldStart(field: Field, size: ScreenSize): number | undefined;
/** 入力できる欄か */
export declare function isInputField(f: Field): boolean;
/**
 * 欄の**位置由来の識別子**（`f<row>c<col>`。例 `f20c7`）。
 *
 * ## 意味的な安定は主張しない
 *
 * 5250 は欄の名前を電文で運ばない（GUI 構造体の `id` すらこちらで振っている）ので、
 * **導出した識別子はどれもレイアウト変更に耐えない**。設計の巧拙ではなくプロトコルの性質。
 *
 * そのうえで**壊れ方を局所に留める**ためにこの形にしてある:
 *
 * - `(row,col)` 由来 → **その欄が動いたときだけ**変わる
 * - `index`（連番） → **手前の欄が 1 つ増減しただけで全部ずれる**
 *
 * 用途は「いま見つけた欄をもう一度指す」「DOM のセレクタ」「重複検出」。
 * **レイアウト変更に耐える指し方が要るなら `fieldAfterLabel`**（見えている文字に錨を打つ）。
 *
 * ## なぜ `Field` に持たせないのか
 *
 * **規則を 1 か所に置く**のが目的で、それはこの関数が唯一の実装であることで達せられる。
 * 型に必須の属性として足すと、テストの器 100 箇所以上が一斉に壊れ、**churn に見合わない**。
 * 外へ出す口（MCP の `structuredContent`、DOM の属性）では**ここで derive して載せる**。
 */
export declare function fieldId(field: Pick<Field, "row" | "col">): string;
/** `id`（`f<row>c<col>`）で欄を引く */
export declare function fieldById(snapshot: ScreenSnapshot, id: string): Field | undefined;
/**
 * `pos` の**次の入力欄**（Tab 相当）。
 * 末尾まで無ければ**先頭へ回り込む**（5250 の Tab と同じ）。
 */
export declare function nextInputField(snapshot: ScreenSnapshot, pos: number): Field | undefined;
/** `pos` の**前の入力欄**（BackTab 相当）。先頭まで無ければ末尾へ回り込む */
export declare function prevInputField(snapshot: ScreenSnapshot, pos: number): Field | undefined;
/**
 * **カーソル送り（FCW 0x88nn）の番号が指す欄**（ACS `FFT5250.nextNonByPassInputFieldPos` の `getStandardFieldList().elementAt(n-1)`）。
 * 番号は**継続欄の 2 区間目以降を数えない**欄の並びでの 1 起点の番号——`index`（全区間を数える）とは、前に継続欄があるとずれる
 * （`20260921-hllapi-tab-acs` の節目の点検の指摘）。ACS はスクロールバーの欄も数えないが、当 PJ の欄の一覧にスクロールバーは入らない
 */
export declare function progressionTarget(fields: readonly Field[], n: number): Field | undefined;
/**
 * **カーソル送りの番号が、欄の表の数（区間も保護欄も数える）以内なのに区間を数えない並びの外か**（`20260928-progression-range`）。
 * ACS `FFT5250.nextNonByPassInputFieldPos` は番号を欄の表の数で検査してから並び（`getStandardFieldList`）で引くので、この範囲では
 * 配列の外を引いて例外になり、**打鍵が捨てられてカーソルは動かない**（実機の ACS のコア・DSM の PROGRANGE: Tab で 3,10 のまま、満杯まで打つと
 * 最終桁 3,15 に留まる。`scripts/acs-probe/progression-range.txt`）。表の数を超える番号・0 は例外にならず画面順へ倒れる
 */
export declare function progressionStuck(fields: readonly Field[], n: number): boolean;
/** 欄のカーソル送りの番号（`progressionTarget` と同じ並びでの 1 起点。継続欄の 2 区間目以降は並びに無いので undefined） */
export declare function progressionNumberOf(fields: readonly Field[], f: Field): number | undefined;
/**
 * **Tab の行き先**（1 起点の位置。ACS `PS5250.processTab` → `FFT5250.nextNonByPassInputFieldPos`。`20260921-hllapi-tab-acs`）。
 * - カーソルの下の欄がカーソル送り（FCW 0x88nn）を持ち、送り先がバイパスでなければそこ
 * - そうでなければ、カーソルより後で始まる最初の入力欄（継続欄は先頭の区間だけ）。無ければ先頭の入力欄へ回り込む
 * - DBCS の欄で先頭が SO なら 1 桁進める（O の欄を除く）
 * - カーソル送りの番号が並びの外（`progressionStuck`）なら動かない（`pos` を返す）
 * 入力欄が無ければ `undefined`（ACS は画面のホーム位置へ）
 */
export declare function tabPosition(snapshot: ScreenSnapshot, pos: number): number | undefined;
/**
 * **Backtab の行き先**（1 起点の位置。ACS `PS5250.processBacktab` → `FFT5250.previousNonByPassInputFieldPos(カーソル−1)`）。
 * - カーソルの 1 つ手前以前で始まる最後の入力欄（継続欄は先頭の区間だけ）＝欄の途中ならその欄の先頭。無ければ最後の入力欄へ回り込む
 * - 欄の先頭にいて、そこへカーソル送りで来る欄があれば、そちら（ACS はカーソル送りを逆にも辿る）
 * - カーソルの手前が SO なら、その SO の手前から探す。着いた欄の先頭が SO なら 1 桁進める（O の欄を除く）
 * 入力欄が無ければ `undefined`（ACS はカーソルを動かさない）
 */
export declare function backtabPosition(snapshot: ScreenSnapshot, pos: number): number | undefined;
/**
 * 画面を**文字の並び**として取る（改行なしの固定長。長さは `rows * cols`）。
 *
 * **`hllapi-ps.ts` の `psBytes` とは別物。** あちらは CP932 のバイト列で、
 * 全角が 2 バイトを占める。こちらは**セル 1 つ = 文字 1 つ**（追従セルは空白で埋める）
 * ——JS の文字列として素直に扱えることを優先する。
 */
export declare function screenText(snapshot: ScreenSnapshot): string;
/** 画面上の文字列をすべて探す（1 起点の位置の配列。空なら探さない） */
export declare function findAllText(snapshot: ScreenSnapshot, text: string): number[];
/** 候補の説明（例外に添えて、人がそのまま絞り込めるようにする） */
export interface MatchCandidate {
    row: number;
    col: number;
    /** その位置の周辺の文字（何と紛れているかが分かる） */
    near: string;
}
/**
 * **複数当たった**ことを伝える例外。
 *
 * 黙って先頭を取らない——実機の `WRKSPLF` では 1 つの見出し（`OPT`）が **9 個の欄**を支配し、
 * **行の内容まで重複する**（同じスプール名が 2 行）。**導出できる一意な鍵は存在しない**ので、
 * 曖昧さは利用者に返すしかない。
 *
 * Playwright の strict mode と同じ判断。
 */
export declare class AmbiguousMatchError extends Error {
    readonly candidates: MatchCandidate[];
    constructor(what: string, candidates: MatchCandidate[]);
}
/** 絞り込みの条件（**重ねられる**） */
export interface NarrowOptions {
    /** 行の範囲（両端を含む） */
    rows?: [number, number];
    /** 桁の範囲（両端を含む） */
    cols?: [number, number];
}
/**
 * ラベルと**同じ行**の、その後ろにある入力欄を引く。
 *
 * **これがレイアウト変更に耐える唯一の指し方。** 欄が動いても、ラベルとの関係は変わらない。
 * 壊れるのは**文言が変わったとき**で、それは「画面が本当に変わった」ということなので
 * **壊れるべき場面で壊れる**。
 *
 * ## なぜ「同じ行」に限るのか
 *
 * ラベルと欄が 1 対 1 で並ぶのは**同じ行**のとき（`ユーザー . . . : ___`）。
 * 一覧画面の見出し（`OPT`）は**その下の列に並ぶ N 個**を支配していて、関係が違う。
 * 行をまたいで「次の入力欄」を取ると、**9 個の先頭を黙って返す**——避けたい挙動そのもの。
 *
 * 一覧の欄を指すなら `fieldInRowWith`（行の内容で選ぶ）を使うこと。
 *
 * **同じラベルが複数の行にあれば `AmbiguousMatchError`**。`nth` は用意しない
 * （順序依存で事故の元）ので、`rows` / `cols` で絞ること。
 */
export declare function fieldAfterLabel(snapshot: ScreenSnapshot, label: string, opts?: NarrowOptions): Field | undefined;
/**
 * **その文字列を含む行**の入力欄を引く（一覧の行を指す）。
 *
 * **複数当たれば `AmbiguousMatchError`**——実機では行の内容も重複する
 * （同じスプール名が 2 行）。`col` で列を絞るか、より特徴的な文字列を使うこと。
 */
export declare function fieldInRowWith(snapshot: ScreenSnapshot, text: string, opts?: {
    col?: number;
}): Field | undefined;
//# sourceMappingURL=search.d.ts.map