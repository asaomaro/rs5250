/**
 * ジョブ一覧（`QGYOLJOB`）。
 *
 * **出力パラメータの位置が要点**——受信変数(0)・レコード形式情報(3)・リスト情報(5)・
 * エラーコード(12)・経過時間(15) が出力。リスト情報を 3 から読むと
 * **エラーが出ないまま常に 0 件**になる（実際にこれで一度見送りかけた）。
 *
 * 参照: JTOpen(jtopenlite) の OpenListOfJobs /
 *       OpenListOfJobsFormatOLJB0100 に対応する。
 */
import type { CommandConnection } from "../command/command-connection.js";
export interface JobEntry {
    name: string;
    user: string;
    number: string;
    /** 例 "*ACTIVE" / "*JOBQ" / "*OUTQ" */
    status: string;
    /** 例 "S"（システム）/ "B"（バッチ）/ "I"（対話）/ "X"（開始） */
    type: string;
    subtype: string;
}
export interface JobListFilter {
    /** 既定 "*ALL"。自分のジョブだけなら "*CURRENT" */
    name?: string;
    user?: string;
    number?: string;
    /** 例 "*"（すべて）/ "B"（バッチ）/ "I"（対話） */
    type?: string;
}
/**
 * ジョブを一覧する。
 *
 * 権限の範囲でしか見えない——一般ユーザーではシステムジョブと自分のジョブが中心。
 */
export declare function listJobs(conn: CommandConnection, filter?: JobListFilter, opts?: {
    max?: number;
}): Promise<JobEntry[]>;
//# sourceMappingURL=job-list.d.ts.map