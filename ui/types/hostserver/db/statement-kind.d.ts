/**
 * SQL 文が「結果を返さない文」か（DML / DDL）を見分ける。
 *
 * **迷ったらクエリ扱い**にする（`false` を返す）。理由は非対称性:
 *
 * - 非クエリ経路へ誤ってクエリを送ると `SQLCODE -518 / 07003`（文が実行可能でない）で
 *   **明確に落ちる**（実機で実測。`20260730-sql-non-query-statements` research F5）
 * - クエリ経路へ誤って非クエリを送ると「この結果セットは取得できません」で落ちる
 *
 * どちらも落ちるだけだが、**知らない語を非クエリと決めつけると、実は SELECT だった文が
 * 実行できなくなる**——DDL/DML を取りこぼすより、知っているクエリ語だけを
 * クエリと認める形のほうが失敗が読みやすい。
 */
/**
 * その SQL は「結果を返さない文」か。
 *
 * 判定は**先頭の 1 語だけ**を見る（語境界つき）。
 * 括弧で始まる文（`(SELECT …) UNION (SELECT …)`）はクエリ。
 */
export declare function isNonQueryStatement(sql: string): boolean;
/**
 * 手続きの呼び出しか。
 *
 * **`?` を許すのはこの文だけ**（`execute.ts`）。CALL の `?` は出力パラメーターの
 * 受け皿で、値を書く場所が無い——これを断ると手続きの結果を画面から見る手段が消える。
 * 一方 DML の `?` は「値を書き忘れた文」であり、通すと NULL を書き込んでしまう。
 */
export declare function isCallStatement(sql: string): boolean;
/**
 * その文の「影響行数」に意味があるか（DML か）。
 *
 * DDL に添えて「0 行に影響しました」と出さないための判定。
 * **`updateCount` の値では区別できない**（上の `ROW_COUNT_HEADS` の説明）。
 */
export declare function isRowCountStatement(sql: string): boolean;
/**
 * パラメータマーカー（`?`）を含むか。
 *
 * 非クエリ経路は `changeDescriptor` を送らない（マーカーが無い文だけを対象にする）ので、
 * **含む文は実行前に断る**。通してしまうとマーカーが埋まらないまま実行され、
 * 何が起きるか分からない（書き込みは取り消せない）。
 *
 * **文字列リテラルとコメントの中の `?` は数えない**（`SET S = '?'` や
 * `DELETE … -- 本当に消す?` は正しい文）。数えると**正しい文を実行前に断ってしまう**。
 */
export declare function hasParameterMarker(sql: string): boolean;
//# sourceMappingURL=statement-kind.d.ts.map