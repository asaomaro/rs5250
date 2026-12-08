/**
 * 生 EBCDIC バイトをカタカナ SBCS（CCSID 930 の SBCS 部＝CP290）で再解釈する。
 * ACS の表示コード切替（半角カナ⇔英小文字）用。英小文字位置がカタカナに化ける。
 */
export declare function katakanaChar(byte: number): string;
/**
 * 生 EBCDIC バイトを英小文字 SBCS（CCSID 939 の SBCS 部＝CP1027）で再解釈する。
 * `katakanaChar` の対。**カタカナ系ホスト（930/5026）で「英」表示にするときに使う**——
 * そちらはセッションのコーデックが既にカタカナ表なので、英字はこの表でしか出せない。
 */
export declare function latinChar(byte: number): string;
/**
 * その CCSID の SBCS 部が**カタカナ側の表**（CP290）か。
 *
 * 「そのまま復号した字がカナと英のどちらの読みか」を決めるのはこれ 1 つで、
 * 画面・保存 HTML・帳票のすべてが同じ答えを使う。**2 表がここに住んでいるので、
 * どちらを使っているかの判定もここに置く**——別の場所に書き写すと必ずずれる。
 */
export declare function isKatakanaCcsid(ccsid: number | undefined): boolean;
export declare function isKatakana290InvalidChar(ch: string): boolean;
//# sourceMappingURL=katakana.d.ts.map