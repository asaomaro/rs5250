import type { UserVar } from "../telnet/telnet.js";
export declare function terminalTypeFor(ccsid: number, screenSize: "24x80" | "27x132"): string;
export declare function isDbcsCcsid(ccsid: number): boolean;
/**
 * プリンターセッションの端末タイプ名（ACS `DS5250P.initializeTelnet`。`20260921-printer-acs-declaration`）。
 *
 * **DBCS で HPT なしのときだけ `IBM-5553-B01`**、それ以外（SBCS・HPT あり）は `IBM-3812-1`。
 * ~~SBCS/DBCS とも IBM-3812-1。DBCS でも別型番（IBM-5553 系）は不要~~ は誤り——3812 の装置は IGC 属性の帳票を
 * 書き出せず CPA3303 で止まる。ACS の申告なら装置が 5553 として作られ（既存の 3812 の装置も作り変えられる）、
 * 日本語機で IGC の帳票が最後まで届いた。以前 5553-B01 が 8925 になったのは、一緒に送っていた
 * 当 PJ の変数の組のせいだった（PUB400 で当 PJ の組だけ 8925、ACS の組は I902。同 research F2・F3）。
 */
export declare function printerTerminalTypeFor(ccsid: number, transform?: boolean): string;
/** プリンターの申告（端末タイプと、DEVNAME の後ろに送る USERVAR の並び） */
export interface PrinterDeclaration {
    terminalType: string;
    userVars: UserVar[];
}
/**
 * **プリンターの申告を ACS と同じ組にする**（`NVT5250` の `userVarPRTSB` / `userVarPRTDB` / `userVarPRTSBHPT` /
 * `userVarPRTDBHPT` と `insertVariable` の値。`20260921-printer-acs-declaration` research F1）。
 *
 * - 値は ACS の既定: メッセージ待ち行列 QSYSOPR / *LIBL、フォント 11、バッファ 768、IGC 機能 2424J0（日本語。
 *   当 PJ の DBCS の CCSID は日本語だけ）、用紙入れ・封筒 "00"（ESC＋0x00 で送る）、カスタマイズ・オブジェクト *NONE
 * - **KBDTYPE / CODEPAGE / CHARSET / IBMSENDCONFREC は送らない**（ACS はプリンターで送らない）
 * - 装置名（DEVNAME）と資格情報（USER ほか）は telnet 層が別に送る
 */
export declare function printerDeclaration(ccsid: number, transformTo?: string): PrinterDeclaration;
//# sourceMappingURL=terminal-type.d.ts.map