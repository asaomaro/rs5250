/**
 * オブジェクト一覧（`QGYOLOBJ`）。
 *
 * 参照: JTOpen(jtopenlite) の OpenListOfObjects /
 *       OpenListOfObjectsFormatOBJL0100 に対応する。
 */
import type { CommandConnection } from "../command/command-connection.js";
export interface ObjectEntry {
    name: string;
    library: string;
    /** 例 "*PGM" / "*FILE" */
    type: string;
}
export interface ObjectListFilter {
    /** 例 "*ALL" または具体名 */
    name?: string;
    /** 例 "QGPL" / "*LIBL" / "*ALLUSR" */
    library?: string;
    /** 例 "*ALL" / "*PGM" / "*FILE" */
    type?: string;
}
/** オブジェクトを一覧する */
export declare function listObjects(conn: CommandConnection, filter?: ObjectListFilter, opts?: {
    max?: number;
}): Promise<ObjectEntry[]>;
//# sourceMappingURL=object-list.d.ts.map