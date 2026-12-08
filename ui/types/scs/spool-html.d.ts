/**
 * **スプール（帳票）を自己完結 HTML に描き出す。** `renderSpoolPdf` の HTML 版。
 *
 * PDF は「紙に落とす」ためのもので、開くのに閲覧環境が要り、差分も取れない。
 * こちらはブラウザだけで開けて、ページを行き来でき、テキストとして検索・コピーできる。
 * 印刷すればページ区切りも保たれる（`@media print` の `break-after`）。
 *
 * ## 守っている約束（`screen-html.ts` と同じ）
 *
 * - **決定的**: 同じ入力から必ず同じ HTML が出る。`Date.now()` / `Math.random()` を呼ばず、
 *   日時は `meta` で受け取る。差分が取れることがエビデンスの前提。
 * - **自己完結**: 外部の CSS / JS / Web フォント / 画像を一切参照しない。
 * - **押せる部品を置かない**: 読み取り専用の記録なので入力欄もボタンも出さない
 *   （ページ送りだけは例外。読むために要る）。
 *
 * ## 桁がずれない理由
 *
 * `LogicalPage.lines` の 1 行は**桁詰めされた文字列**だが、全角文字は 1 文字で 2 桁を占める
 * （`ScsDecoder.putWide` が継続桁に空文字列を置き、`join("")` で落ちるため）。
 * 素のテキストとして流すと、開いた環境のフォントが全角を 1 桁で描いた瞬間に以降が左へずれる。
 * **全角は必ず `width:2ch` の箱に入れる**——必要な前提が「ASCII が等幅」だけになる。
 * 全角の判定は `isFullWidth`（core に一本化した East Asian Width の表）を使う。
 */
import type { LogicalPage } from "./scs.js";
import { type SbcsReading } from "./report-line.js";
/** エビデンスの見出しに載せる情報。**日時は呼び出し側が渡す**（この層は時計を持たない） */
export interface SpoolHtmlMeta {
    /** 取得日時（ISO 8601） */
    capturedAt?: string;
    sessionId?: string;
    /** 接続先（`host:port` 等） */
    host?: string;
    /** スプール識別子（`wait_spool` / `list_spools` が返す spoolId） */
    spoolId?: string;
    /** ページの題。省略時は既定の文言 */
    title?: string;
    /** 自由記述の注記 */
    note?: string;
}
/**
 * **描き方の指定**（メタ情報＝見出しに載る事実とは別物なので分けて受ける）。
 * どれも**開いたときの状態**でしかない——読み手はページ内で切り替えられる。
 */
export interface SpoolHtmlStyle {
    /**
     * SO/SI マークの**開いたときの見せ方**（既定 `none`＝非表示）。
     *
     * 非表示 → 薄目 → 濃目 をページ内で順送りできる（画面 HTML と同じ 3 値）。印は桁を
     * 占めない（桁の境目に重ねて描く）ので、**どの状態でも桁は 1 つも動かない**。
     */
    shiftMarks?: ShiftMarkView;
    /** 表示コード切替（カナ ⇄ 英）。渡すと両方の読みを HTML に入れる */
    sbcs?: SpoolSbcsToggle;
    /** 開いたときのフォント（`EVIDENCE_FONTS` の id。既定は先頭＝標準） */
    font?: string;
}
/**
 * 表示コード切替の指定。`host` は**そのまま描いた字がどちらの読みか**——
 * 帳票の復号コードページを知っているのは呼び出し側だけなので受け取る。
 */
export interface SpoolSbcsToggle {
    host: SbcsReading;
    /** 開いたときにどちらを見せるか（既定は `host`） */
    initial?: SbcsReading;
}
/**
 * SO/SI マークの見せ方。非表示／薄目／濃目（画面 HTML・web-ui の画面設定と同じ 3 値）。
 * **濃目もふつうの文字より薄い**——本物の `{ }` と区別が付かなくなると色を分けた意味が消える。
 */
export type ShiftMarkView = "none" | "dim" | "strong";
/**
 * スプール 1 件ぶんのエビデンス HTML。
 *
 * @param pages 論理ページ（`SpoolReport.pages`／`ScsDecoder` の出力）
 * @param meta 見出しに載せる情報（**日時は呼び出し側が渡す**）
 * @param style 開いたときの見え方（どれもページ内で切り替えられる）
 */
export declare function renderSpoolHtml(pages: readonly LogicalPage[], meta?: SpoolHtmlMeta, style?: SpoolHtmlStyle): string;
//# sourceMappingURL=spool-html.d.ts.map