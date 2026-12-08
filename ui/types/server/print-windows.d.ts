/** 改ページ。論理ページの区切りに使う（ホストが決めた改ページをそのまま出す） */
export declare const PAGE_BREAK = "\f";
export interface WindowsPrintOptions {
    /** キューの名前（`Get-Printer` の Name） */
    printer: string;
    /** 印刷するテキストのパス。改ページは `\f` で区切る */
    file: string;
    /** 等幅フォント名（GDI のファミリー名）。既定 `MS Gothic` */
    font?: string;
    /** フォントサイズ（pt）。既定 8（PDF 側と合わせる） */
    size?: number;
    /** ファイルへ出す（`Microsoft Print to PDF` 等をダイアログ無しで使うとき。主に検証用） */
    outFile?: string;
}
/**
 * 印刷の子プロセス（`lp`・Windows の PowerShell）を待つ上限。**帳票の応答を待たせている**ので無限には待たない
 * （`20260921-printer-hold-response` の独立点検の指摘）。lp はキューへ投げるだけですぐ返り、PowerShell も描いてドライバーへ
 * 渡すまで。普段は数秒で終わる
 */
export declare const PRINT_TIMEOUT_MS = 120000;
/**
 * PowerShell を起動して印刷する。
 *
 * **`-EncodedCommand` で渡す**——スクリプトを一時ファイルに書くと実行ポリシーに
 * 引っかかる環境があるし、ディスクに置く必要も無い。
 */
export declare function printOnWindows(opts: WindowsPrintOptions, warn: (msg: string) => void): Promise<{
    ok: boolean;
    error?: string;
}>;
//# sourceMappingURL=print-windows.d.ts.map