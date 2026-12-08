/**
 * ユーザープロファイル一覧（`QSYRAUTU`）。
 *
 * オープンリスト API ではなく「認可ユーザーの取得」。
 * 受信変数とリスト情報の骨格は同じなので `callOpenList` を使い回す。
 *
 * 参照: JTOpen(jtopenlite) の RetrieveAuthorizedUsers に対応する。
 */
import type { CommandConnection } from "../command/command-connection.js";
export interface UserEntry {
    name: string;
    /** グループプロファイルか */
    isGroup: boolean;
    /** 所属グループ（無ければ空） */
    groupProfile: string;
    text: string;
}
export interface UserListFilter {
    /** 例 "*USER"（ユーザーのみ）/ "*GROUP" / "*MEMBER" */
    selection?: "*USER" | "*GROUP" | "*MEMBER";
    /** ここから始める（空なら先頭から） */
    startingUser?: string;
}
/** ユーザープロファイルを一覧する */
export declare function listUsers(conn: CommandConnection, filter?: UserListFilter, opts?: {
    max?: number;
}): Promise<UserEntry[]>;
//# sourceMappingURL=user-list.d.ts.map