/** 文字集合の指定（`ESC ( <final>` の終端バイト） */
export type CharsetId = "ascii" | "dec-special" | "uk" | "other";
export declare function charsetFor(final: string): CharsetId;
/** 指定中の文字集合で 1 文字を写す */
export declare function mapChar(ch: string, cs: CharsetId): string;
//# sourceMappingURL=charset.d.ts.map