/**
 * **`ScreenSnapshot` を自己完結 HTML に描き出す（自動操作のエビデンス用）。**
 *
 * MCP のテキスト出力（`screenToText`）は桁位置こそ保つが色も強調も無く、属性 run
 * （`attributeRuns`）は機械可読でも人の目には読めず、ANSI（`screenToAnsi`）は端末でしか
 * 見えない。「操作の結果を人に見せて残す」にはどれも足りない——そこを埋めるのがここ。
 *
 * ## 守っている約束
 *
 * - **決定的**: 同じ入力から必ず同じ HTML が出る。`Date.now()` / `Math.random()` を呼ばず、
 *   日時のような非決定要素は `meta` で受け取る。差分が取れることがエビデンスの前提。
 * - **自己完結**: 外部の CSS / JS / Web フォント / 画像を一切参照しない。ネットワークの無い
 *   場所で開いても同じに見える。
 * - **単票と履歴で描画経路を分けない**: どちらも `screenFigure()` を通る。分けると
 *   「1 枚で見たときと履歴で見たときで違う」が起こり、証拠として信用できなくなる。
 * - **押せる部品を置かない**: 読み取り専用の記録なので `<input>` も AID ボタンも出さない
 *   （出すと「押せる」と誤解させる）。
 *
 * ## 桁がずれない理由（ここが忠実さの核）
 *
 * 桁は `ch`、行高は `1.25em` で数える。**全角セルは必ず `width:2ch` の箱に入れる**——
 * web-ui（`ScreenGrid.vue`）は East Asian Width が Ambiguous な文字（U+2212 `−`・罫線・
 * ギリシャ等）だけを箱に入れ、確実に全角の字はフォントに任せているが、**配布 HTML は
 * Web フォントを持てない**ので、開いた環境のフォント次第で崩れる余地を残せない。
 * 全部箱に入れれば必要な前提は「ASCII が等幅」だけになる。
 */
import type { ScreenSnapshot } from "./screen/types.js";
import { type ColumnSeparatorStyle } from "./screen/column-separator.js";
/** エビデンスの見出しに載せる情報。**日時は呼び出し側が渡す**（この層は時計を持たない） */
export interface ScreenHtmlMeta {
    /** 取得日時（ISO 8601）。呼び出し側が `new Date().toISOString()` 等で採る */
    capturedAt?: string;
    sessionId?: string;
    /** 接続先（`host:port` 等） */
    host?: string;
    /** ジョブ識別子（`番号/ユーザー/ジョブ名`） */
    job?: string;
    /** ページの題。省略時は既定の文言 */
    title?: string;
    /** 自由記述の注記 */
    note?: string;
}
/**
 * **描き方の指定**（メタ情報＝見出しに載る事実とは別物なので分けて受ける）。
 */
export interface ScreenHtmlStyle {
    /**
     * SO/SI マークの**開いたときの見せ方**（既定 `none`＝非表示）。
     *
     * **非表示 → 薄目 → 濃目 はページ内で順送りできる**（CSS だけのトグル。`TOGGLE_CSS` 参照）
     * ので、ここで決まるのは初期状態だけ。web-ui は画面と同じ状態で開くために渡す。
     */
    shiftMarks?: ShiftMarkView;
    /**
     * **表示コードの切り替え**（カナ ⇄ 英）を付ける。
     *
     * 渡すと、SBCS の生バイトを**もう一方の表で読み直した字も HTML に入れ**、
     * ページ内で差し替えられるようにする（CSS だけのトグル。`TOGGLE_CSS` 参照）。
     * 読み直しても字が 1 つも変わらない画面には切り替えを出さない。
     */
    sbcs?: SbcsToggle;
    /**
     * 開いたときのフォント（`EVIDENCE_FONTS` の id。既定は先頭＝標準）。
     *
     * **ページ内で候補を順送りできる**（CSS だけのトグル）ので、ここで決まるのは初期状態だけ。
     * web-ui は画面と同じ字で開くために渡す。
     */
    font?: string;
    /**
     * 桁区切り（DSPATR(CS)）の見せ方（既定 `dot`＝ACS の既定）。web-ui は画面と同じ絵にするために渡す。
     * ページ内の切り替えは持たない——SO/SI と違って「制御桁の正体を確かめる」用途が無く、
     * 描いた状態がそのまま画面の見え方の記録になるため。
     */
    columnSeparator?: ColumnSeparatorStyle;
    /**
     * 暗色（既定の見え方）の端末配色（既定 `classic`）。web-ui の「外観 > 5250 端末」と同じ 2 種:
     * `classic`＝ACS の標準色、`soft`＝淡いフォスファ調（以前の既定）。
     * ページ内の明暗の切り替え（ペーパー調）はどちらでも同じ。
     */
    palette?: TerminalPalette;
}
/** 端末の配色（web-ui の `t5250` / `t5250-soft` に対応） */
export type TerminalPalette = "classic" | "soft";
/**
 * 表示コード切替の指定。
 *
 * **切り替えとは「もう一方の表で読み直すこと」**——CCSID 930 の SBCS 部（CP290）と
 * 939 の SBCS 部（CP1027）はカタカナと英小文字の位置が入れ替わった鏡像である
 * （web-ui の `KanaView` と同じ考え方）。
 */
export interface SbcsToggle {
    /**
     * **そのまま描いた字がどちらの読みか。** ホストの CCSID を知っているのは呼び出し側だけなので
     * ここで受け取る。こちらは「もう一方」を生バイトから作るだけ。
     */
    host: SbcsReading;
    /** 開いたときにどちらを見せるか（既定は `host`＝ホストが返した字そのまま） */
    initial?: SbcsReading;
}
/** SBCS の読み。カナ（CP290 系）／英（CP1027 系） */
export type SbcsReading = "kana" | "latin";
/**
 * SO/SI マークの見せ方。非表示／薄目／濃目（web-ui の画面設定「SO/SI 表示」と同じ 3 値）。
 *
 * **濃目もふつうの文字より薄い**——桁の色そのままにすると本物の `{ }` と区別が付かず、
 * 色を分けた意味が消える。薄目は淡すぎて読み取りにくい環境があるので、その中間を用意する。
 */
export type ShiftMarkView = "none" | "dim" | "strong";
/** 履歴 1 コマ。画面と、その画面を出した操作 */
export interface ScreenHistoryEntry {
    screen: ScreenSnapshot;
    /** この画面の直前に送った AID キー（最初の画面には無い） */
    key?: string;
    capturedAt?: string;
    note?: string;
}
/**
 * 1 画面ぶんのエビデンス HTML。
 *
 * @param snap 画面スナップショット
 * @param meta 見出しに載せる情報（**日時は呼び出し側が渡す**。この関数は時計を持たない）
 */
export declare function renderScreenHtml(snap: ScreenSnapshot, meta?: ScreenHtmlMeta, style?: ScreenHtmlStyle): string;
/**
 * 複数画面を 1 つにまとめ、前後にたどれるようにした完全版。
 *
 * **画面の描画は `renderScreenHtml` と同一**（どちらも `screenFigure()` を通る）。
 * ここが分かれると「1 枚で見たときと履歴で見たときで絵が違う」ことになり、
 * エビデンスとして成立しなくなる。
 */
export declare function renderScreenHistoryHtml(entries: readonly ScreenHistoryEntry[], meta?: ScreenHtmlMeta, style?: ScreenHtmlStyle): string;
//# sourceMappingURL=screen-html.d.ts.map