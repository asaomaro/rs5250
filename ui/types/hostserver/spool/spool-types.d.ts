/**
 * スプールファイルの型。
 *
 * 一覧（コマンドサーバー経由）と中身取得（ネットワーク印刷サーバー）の**両方が使う**ため
 * 独立させてある。一覧の結果 `SpoolEntry` はそのまま中身取得へ渡せる（`SpoolId` を含む）。
 */
/** スプールを一意に指す識別子 */
export interface SpoolId {
    /** 例 "WEBEMU01" */
    jobName: string;
    /** 例 "USER" */
    jobUser: string;
    /** 例 "672961" */
    jobNumber: string;
    /** 例 "QPJOBLOG" */
    fileName: string;
    /** 同一ジョブ内での連番 */
    fileNumber: number;
}
/** 一覧で得られる情報 */
export interface SpoolEntry extends SpoolId {
    outputQueue: string;
    outputQueueLibrary: string;
    /** 例 "READY" / "HELD" / "WRITING" */
    status: string;
    /** 状態の生コード（IBM i の数値） */
    statusCode: number;
    totalPages: number;
    copiesLeft: number;
    userData: string;
    formType: string;
    jobSystemName: string;
    /** 例 "2026-07-18"（IBM i の CYYMMDD を変換したもの） */
    dateOpened: string;
    /** 例 "16.46.05" */
    timeOpened: string;
    /** バイト数（size × multiplier） */
    size: number;
    priority: string;
}
/**
 * 一覧の絞り込み。
 *
 * **各配列は最低 1 件必要**（0 件だと `GUI0011` / `GUI0012` で弾かれる）ため、
 * 未指定の項目には `*ALL` を入れて送る。
 */
export interface SpoolListFilter {
    /** 既定は `*CURRENT`（接続ユーザー） */
    user?: string;
    outputQueue?: string;
    outputQueueLibrary?: string;
    /** 例 "*READY" */
    status?: string;
    formType?: string;
    userData?: string;
}
/** 状態コードを名前にする。未知のコードも情報を落とさない */
export declare function statusName(code: number): string;
/**
 * IBM i の CYYMMDD（世紀 1 桁 ＋ 年月日 6 桁）を ISO 形式にする。
 *
 * 世紀は 0 = 1900 年代、1 = 2000 年代。空欄なら空文字を返す。
 */
export declare function cyymmddToIso(cyymmdd: string): string;
/** HHMMSS を hh.mm.ss にする */
export declare function hhmmssToReadable(hhmmss: string): string;
//# sourceMappingURL=spool-types.d.ts.map