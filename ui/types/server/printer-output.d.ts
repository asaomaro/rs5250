import type { SpoolReport } from "@ts5250/tn5250";
import { type PdfOptions } from "./pdf.js";
/**
 * プリンターセッションの受信スプールに対するサーバー側処理（PDF 自動蓄積・物理自動印刷）。
 * 設定は**プロファイル由来のみ**（ブラウザ直指定は受けない）。出力先・プリンターは信頼された値とする。
 */
export interface PrinterOutputConfig {
    /** 受信ごとに PDF を貯めるディレクトリ（プロファイル設定） */
    autoPdfDir?: string;
    /**
     * 受信ごとに自動印刷するプリンター名。
     *
     * 宛先の解釈は OS に任せる——Linux/macOS は `lp -d`、Windows は
     * プリントキューの名前（`Get-Printer` の Name）。
     */
    autoPrint?: string;
    /** PDF 生成オプション（フォント・サイズ等） */
    pdf?: PdfOptions;
    /**
     * 受信データがホスト変換済みの印刷データか（HPT）。
     *
     * true なら**受信したバイト列をそのままプリンターへ流す**（`lp -o raw`）。
     * ホストが決めた書式・フォント・改ページのまま印刷される＝本来の印刷経路。
     * false（既定）は帳票を PDF へ起こして印刷する——当アプリの再現なので体裁は元と異なる。
     */
    rawPrint?: boolean;
}
export interface HandleReportResult {
    /** PDF を保存できたときの保存先 */
    pdfPath?: string;
    /** PDF 保存に失敗した理由（UI へ出す。warn も従来どおり呼ぶ） */
    pdfError?: string;
    /**
     * PDF は**作れない設定なので作らなかった**（ホスト変換の印刷データ。理由は `pdfError`）。失敗ではない——
     * これを失敗と数えると、ホスト変換と PDF 保存先を両方設定したとき帳票ごとに応答を止め、再試行でも抜けられなかった（独立点検の指摘）
     */
    pdfSkipped?: true;
    /** 印刷を投げられたか */
    printed?: boolean;
    /** 送信先プリンター名（autoPrint 設定時） */
    printer?: string;
    /** 印刷に失敗した理由 */
    printError?: string;
}
/**
 * 論理ページを 1 本のテキストにする。**改ページは `\f`**——受け手（`print-windows.ts`）は
 * ここで紙を分ける。ホストが決めた改ページをそのまま紙に写すため、行を詰めない。
 */
export declare function pagesAsText(report: SpoolReport): string;
/**
 * 受信スプールを設定に従って PDF 保存／印刷する。autoPdfDir も autoPrint も無ければ何もしない。
 * 失敗は warn して継続（機能を degrade。受信自体は妨げない）。
 */
export declare function handleReport(report: SpoolReport, cfg: PrinterOutputConfig, warn?: (msg: string) => void, now?: () => number): Promise<HandleReportResult>;
//# sourceMappingURL=printer-output.d.ts.map