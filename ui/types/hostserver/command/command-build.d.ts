import type { CommandTemplate } from "./command-template.js";
/**
 * **テンプレートから CL コマンド文字列を組み立てる。純関数**（ホストに触らない）。
 *
 * `CommandConnection.run()` は文字列を投げるだけなので、間違いは**実行するまで分からない**。
 * ここで**打つ前に**言い切れることを全部言う——知らないキーワード・必須の抜け・
 * 許されない値・桁溢れ。そして**引用を機械にやらせる**。
 *
 * > 引用を手で書くのは事故のもとで、このリポジトリでも踏んでいる
 * > （`scripts/build-empsfl.mjs` の「SO/SI が引用符の入れ子を壊す」）。
 */
/** 1 パラメータに渡せる値。配列は繰り返し（`KWD(A B C)`） */
export type CommandValue = string | number | readonly (string | number)[];
export interface BuildOptions {
    /**
     * **テンプレートに無いキーワードを通す**（既定 false）。
     * 定義より新しいシステムで動かすとき等の逃げ道で、**検証はされない**。
     */
    allowUnknown?: boolean;
}
/**
 * 値を CL の書き方に直す。
 *
 * | 値 | 出力 |
 * |---|---|
 * | `*PROD` のような `*` 始まり | そのまま（特殊値） |
 * | 英数字と `.` `_` `/` `#` `$` `@` `-` だけで**小文字を含まない** | そのまま |
 * | それ以外（空白・小文字・記号） | `'…'` で囲む |
 * | 値の中の `'` | `''` に二重化 |
 *
 * **小文字を引用する**のが肝心——CL は引用しない値を**大文字に畳む**ので、
 * `TEXT(abc)` は `ABC` になってしまう。打った通りに入れたいなら囲むしかない。
 */
export declare function formatValue(value: string | number): string;
/**
 * コマンド文字列を組み立てる。
 *
 * 値の並びは**テンプレートの順**にする（`PosNbr` ではなく定義の並び）——
 * キーワードを書くので順序に意味は無いが、**同じ入力からは同じ文字列**が出るようにしておくと
 * 記録・比較・再現が楽になる。
 */
export declare function buildCommand(tpl: CommandTemplate, values: Readonly<Record<string, CommandValue | undefined>>, opts?: BuildOptions): string;
//# sourceMappingURL=command-build.d.ts.map