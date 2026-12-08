import type { DbConnection } from "./db-connection.js";
import type { ColumnMeta } from "./db-decode.js";
import { type LobOptions, type Row } from "./query.js";
import { type MonitorRecord, type QueryPlan } from "./plan-model.js";
/** 採取モード。`explain only` は提供できない（research F7）ので 2 つだけ */
export type CaptureMode = "run" | "no-rows";
export interface CaptureOptions {
    mode: CaptureMode;
    /** `run` のときの取得上限 */
    limit?: number;
    lob?: LobOptions;
    /** 採取時刻。**純関数側に時計を持ち込まない**ため呼び出し側から渡す */
    at: string;
}
export interface CaptureResult {
    plan: QueryPlan;
    /**
     * 同じ採取に含まれる**他の文の計画**（実行順）。組が 1 つのときは付かない。
     * 手続きの `CALL` は中のカーソルごとに別の組になるので、ここに 2 本目以降が入る。
     * **`plan` はそのまま**——既存の保存済み JSON・実行履歴の形を変えないため。
     */
    plans?: QueryPlan[];
    /**
     * `plans` の中で `plan` と同じ記録から作られたものの位置。
     * **文テキストでは突き合わせられない**——`plan` は利用者が書いた文（`CALL …`）を名乗り、
     * `plans` の要素は中のカーソルの文を名乗るため。画面はこれを初期選択にする。
     */
    primaryIndex?: number;
    /** `run` のときだけ。`no-rows` では返さない */
    rows?: Row[];
    columns?: ColumnMeta[];
    /** 取得上限で打ち切ったか */
    truncated?: boolean;
    /**
     * 採取そのものは成功したが伝えるべきこと。
     * **`ENDDBMON` の失敗はここに入る**——記録は採れているので失敗にはしないが、
     * モニターが残った可能性は黙らない。
     */
    warnings: string[];
}
/**
 * QTEMP に作るモニター表の名前。**システム名の上限 10 文字**に収める。
 *
 * 採取ごとに変える——前回の残骸（`ENDDBMON` が届かずに残った表）と衝突させないため。
 * 一意性の種は呼び出し側から渡す（この層に時計を持ち込まないのと同じ理由で、
 * テストから決定的に固定できるようにする）。
 */
export declare function monitorTableName(seed: number): string;
/** モニター表を読む。**列を明示する**（CCSID 65535 の 3 列を避ける。research F8） */
export declare function readMonitorRecords(conn: DbConnection, table: string): Promise<MonitorRecord[]>;
/**
 * 自ジョブの DB モニターで実行計画を採る。
 *
 * @throws `As400Error("HOST_SERVER_UNSUPPORTED")` `STRDBMON` が通らないとき（**文は実行していない**）
 * @throws `As400Error("PROTOCOL_ERROR")` 計画記録が 1 件も採れなかったとき
 *         （**空の計画を成功として返さない**）
 * @throws 対象の文自身のエラー（`SqlError` 等）。**後始末は済ませてから投げ直す**
 */
export declare function capturePlan(conn: DbConnection, sql: string, opts: CaptureOptions): Promise<CaptureResult>;
//# sourceMappingURL=plan-capture.d.ts.map