import type { ScreenSnapshot, ScreenColor } from "@ts5250/tn5250";
/**
 * 画面応答に含めるもの。
 * `grid` / `fields` / `attributes` はテキストのセクション、
 * **`ansi` だけは「色つきで描く」という描画指定**で、`screenToText` は無視する
 * （人向けの別ブロックとして `screenToAnsi` で出す。mcp-tools の `screenResult` が担当）。
 */
export type ScreenSection = "grid" | "fields" | "attributes" | "ansi";
export interface FormatOptions {
    /** 含めるセクション（既定: grid と fields の両方） */
    include?: ScreenSection[];
    /** グリッドの行範囲（1 始まり・両端含む）。省略時は全行 */
    rows?: {
        from: number;
        to: number;
    };
}
/**
 * 表示属性が同じセルの連なり（1 始まり・`len` 桁）。
 * 画面 1 枚ぶんのセルを全部返すと大きすぎるので、**変わり目だけ**を返す。
 */
export interface AttrRun {
    row: number;
    col: number;
    len: number;
    color: ScreenColor;
    reverse?: boolean;
    underline?: boolean;
    blink?: boolean;
    columnSeparator?: boolean;
    nonDisplay?: boolean;
}
/**
 * **画面を ANSI エスケープ付きのテキストにする（人が端末で見る用）。**
 *
 * 色・反転・下線・点滅をそのまま SGR に写す。桁区切り（CS）は ANSI に相当が無いので落とす
 * （落とすのは見た目の線だけで、`attributes` セクションには残る）。
 * 行頭で属性を初期化し、属性が変わった桁でだけエスケープを出す。
 */
export declare function screenToAnsi(snap: ScreenSnapshot, opts?: FormatOptions): string;
/**
 * **表示属性の変わり目を run で返す（LLM が読む用）。**
 *
 * 既定の見た目（緑・装飾なし）だけの連なりは落とす——画面の大半がそれなので、
 * 残すと「どこが強調されているか」が埋もれる。
 */
export declare function attributeRuns(snap: ScreenSnapshot, opts?: FormatOptions): AttrRun[];
/**
 * ScreenSnapshot を LLM 可読の固定テキスト形式にする（spec「MCP テキスト画面形式」）。
 * cells をそのまま平坦化するため SO/SI・属性桁も 1 桁保持され、桁位置がテキスト上でもズレない。
 */
export declare function screenToText(snap: ScreenSnapshot, opts?: FormatOptions): string;
//# sourceMappingURL=format.d.ts.map