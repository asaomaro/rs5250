import type { DbConnection } from "./db-connection.js";
/**
 * 潰された日本語を戻す。戻しきれない文字が 1 つでもあれば `undefined`。
 *
 * @returns 読める論理名、または戻せないとき `undefined`
 */
export declare function unmangleColumnText(text: string): string | undefined;
/**
 * モニター表の列 → 論理名。**引けなければ空の表**を返す（列名のまま出るだけ）。
 *
 * `COLUMN_TEXT` が空なら `COLUMN_HEADING` を見る。見出しは列名そのものが入っている
 * ことがある（`QQI1` の見出しが `QQI1`）ので、**列名と同じなら採用しない**。
 */
export declare function monitorColumnLabels(conn: DbConnection): Promise<ReadonlyMap<string, string>>;
//# sourceMappingURL=plan-column-text.d.ts.map