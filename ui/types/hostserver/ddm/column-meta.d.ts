import type { DbConnection } from "../db/db-connection.js";
import type { ColumnLayoutInput } from "./record-layout.js";
export { assertIdentifier } from "@ts5250/base";
/**
 * 列の情報を宣言順で返す。
 *
 * **`ORDER BY ORDINAL_POSITION` は必須**——`buildRecordLayout` が宣言順に
 * オフセットを積み上げるため、並びが変わるとレコード全体がずれる。
 *
 * `CCSID` も取る。書き込みは列ごとの CCSID で符号化する（design D1）。
 */
export declare function fetchColumnLayout(db: DbConnection, library: string, table: string): Promise<ColumnLayoutInput[]>;
//# sourceMappingURL=column-meta.d.ts.map