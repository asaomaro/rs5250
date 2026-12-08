import type { LogicalPage } from "@ts5250/scs";
/**
 * 論理ページ（等幅グリッド）→ PDF。等幅フォントで各行を描画し、ページ＝改ページ。
 *
 * 埋め込むフォントは**システムから探す**（`pdf-font.ts`）。Linux は Noto Sans Mono CJK、
 * Windows は MS ゴシック等。パスを 1 本焼き込んでいたため、Windows では
 * `C:\usr\share\fonts\…` を探しに行って必ず失敗していた（利用者の報告）。
 * 見つからない場合は標準 Courier にフォールバックする（SBCS のみ・DBCS は化ける）。
 */
export interface PdfOptions {
    /** 埋め込むフォントのパス（TTF/OTF/TTC）。省略時はシステムから探す（`pdf-font.ts`） */
    fontPath?: string;
    /** .ttc コレクションから選ぶ postscript 名（例 `MS-Gothic` / `NotoSansMonoCJKjp-Regular`） */
    fontName?: string;
    /** フォントサイズ（pt）。既定 8（132 桁でも LETTER に収まる） */
    fontSize?: number;
    /** ページサイズ（pdfkit 準拠。既定 LETTER） */
    pageSize?: string;
    /** 余白（pt）。既定 36 */
    margin?: number;
}
export declare function renderSpoolPdf(pages: LogicalPage[], opts?: PdfOptions, warn?: (msg: string) => void): Promise<Buffer>;
//# sourceMappingURL=pdf.d.ts.map