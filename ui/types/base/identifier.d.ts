/**
 * 許す形。英大文字・数字・`_$#@` の 1〜10 文字（システム名の最大長）。
 *
 * **SQL への文字列連結を避けられない箇所の防壁**でもある
 * （`QSYS2.SYSCOLUMNS` の絞り込みにパラメータマーカーを使えないため）。
 */
export declare const IDENTIFIER_PATTERN: RegExp;
/** 妥当か（UI の入力チェック用。例外を投げない） */
export declare function isValidIdentifier(value: string): boolean;
/** 検証して正規化（前後空白除去＋大文字化）した名前を返す。不正なら例外 */
export declare function assertIdentifier(value: string, what: string): string;
//# sourceMappingURL=identifier.d.ts.map