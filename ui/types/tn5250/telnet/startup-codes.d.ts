/**
 * **起動応答のコードの表**（`startup-record.ts` から切り出した。`20260921-startup-codes-japanese` の節目の点検の指摘）。
 * 表を CCSID 37 の codec を読み込まない所に置き、ブラウザ入口から一覧を出せるようにした——web-ui の日本語の表
 * （`STARTUP_CODE_MEANING_JA`）と揃っていることを、web-ui のテストがこの一覧と直接比べて固定する（手書きの一覧を 2 つ持たない）。
 */
/**
 * 起動応答コード（tn5250 printsession.c）。成功＝セッション確立、他＝失敗。
 * **I906 を成功に入れているのは、セッションを続ける点で ACS と揃うため**: ACS `DS5250.processStartUpConfirmation` は、診断情報つきのレコード（ヘッダの印 0x90。
 * 実機の起動応答はこれ）なら I901・I902 以外では
 * 開始の処理（装置名を窓の題名に採る等）をしないが、続く画面（サインオン画面）はそのまま処理する。当 PJ は装置名も採る
 * ——ホストが知らせた装置名（ジョブ名の出どころ）を捨てないため。装置名の扱いは暫定（`20260927-startup-code-others` decisions D1。I906 の実機での見え方は未確認）
 */
export declare const STARTUP_SUCCESS_CODES: ReadonlySet<string>;
export declare function startupCodeMeaning(code: string): string;
/**
 * **既知の起動応答コードか**（`20260802-device-busy-record`）。
 *
 * 起動応答は成功でも失敗でも返る。**失敗のときは装置名が入らない**
 * ——割り当てられていないのだから当然で、`I902` のような成功応答とは長さが違う。
 *
 * そのため「装置名が入っているか」で起動応答を見分けると、**失敗応答を取りこぼす**。
 * 取りこぼすと 5250 のデータストリームとして解析され、`expected ESC, got 0x…` という
 * **こちらの解析器が壊れたように見える警告**だけが残り、本当の理由（`8902` 等）は消える。
 *
 * 見分けは**コードの既知性**で行う。`CODE_MEANING` を唯一の出所にしてあるので、
 * コードを足せば判定も一緒に付いてくる。形の正規表現（`^[A-Z0-9]\d{3}$`）だけより厳しく、
 * 通常のデータストリームを誤って食べる恐れは**増えない**。
 */
export declare function isKnownStartupCode(code: string): boolean;
/** 知っている起動応答のコード（web-ui の日本語の表 `STARTUP_CODE_MEANING_JA` と揃っていることをテストで固定する） */
export declare function knownStartupCodes(): string[];
//# sourceMappingURL=startup-codes.d.ts.map