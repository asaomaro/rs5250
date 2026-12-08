/** SBCS の読み。カナ（CP290 系）／英（CP1027 系） */
export type SbcsReading = "kana" | "latin";
/** 行を分けた 1 区間 */
export type ReportSeg =
/** 半角の連なり。`alt` があれば読みで字が変わる（無ければどちらの読みでも同じ） */
{
    kind: "text";
    text: string;
    alt?: string;
}
/** 全角 1 文字（2 桁の箱に入れる） */
 | {
    kind: "wide";
    text: string;
};
/**
 * 描けない字を半角スペースに落とす（ACS と同じ。web-ui の `displayText` と同じ扱い）。
 *
 * **そのまま復号した字にも掛ける。** 帳票の復号コードページにマップの無いバイトを
 * コーデックは U+FFFD で返すので、素通しすると `◆`（U+FFFD の字形）が本文に混ざる
 * ——DSPFMT の帳票で実際に出た（利用者の報告。CCSID 1399 では 256 中 29 バイトが該当）。
 * しかも U+FFFD は**多くのフォントで全角幅**なので、1 桁のはずが 2 桁を占めて行がずれる。
 *
 * EBCDIC の SBCS 表は 256 バイト中 96 バイトを制御文字（C0 / DEL / C1）へ写すので、
 * 読み直した先が制御文字になることもある。そちらも豆腐（□）になるので同じく伏せる。
 */
export declare function displayableChar(ch: string): string;
/**
 * 1 行を区間に分ける。
 *
 * @param line   `LogicalPage.lines` の 1 行
 * @param raw    `LogicalPage.raw` の同じ行（桁ごとの生バイト）。無ければ読み直さない
 * @param alt    もう一方の読み。`undefined` なら 1 通りだけ
 */
export declare function reportLineSegs(line: string, raw?: readonly (number | undefined)[], alt?: SbcsReading): ReportSeg[];
/**
 * **重ねて描く字の見せ方**（`LogicalPage.decor[].glyphs`。重ね打ちで下になった字・半分の幅の字）。読みを切り替えたときは生バイトを読み直す
 * （`reportLineSegs` と同じ規則）。全角の判定は同じ `isFullWidth`——全角は 2 桁の箱に入れる
 */
export declare function overGlyphView(g: {
    text: string;
    scale: number;
    raw?: number | undefined;
}, alt?: SbcsReading): {
    text: string;
    wide: boolean;
    scale: number;
};
/**
 * **罫線の線の見た目**（ACS `JPSGridLine.getStroke`: 細は 0.75 pt・太は 1.5 pt・二重は 2 本〔太さは細か太のまま〕・点線は 7.2 の破線）。
 * 画面・配布 HTML の CSS の値に使う（PDF は pt をそのまま使う）
 */
export declare function ruleLook(r: {
    dotted: boolean;
    weight: "thin" | "bold" | "pair";
}): {
    px: number;
    style: "solid" | "dotted" | "double";
    pt: number;
};
/** その行に「読み直すと字が変わる桁」があるか */
export declare function lineHasAlt(line: string, raw: readonly (number | undefined)[] | undefined, alt: SbcsReading): boolean;
//# sourceMappingURL=report-line.d.ts.map