export interface StartupResponse {
    /** 例 "I902"（成功）/ "8902"（装置が使用中）。意味は `startupCodeMeaning` */
    code: string;
    /** システム名（例 "PUB400"） */
    system: string;
    /** **実際に割り当てられた**装置名（例 "QPADEV001P"）。対話ジョブのジョブ名でもある */
    device: string;
}
export { STARTUP_SUCCESS_CODES, startupCodeMeaning, isKnownStartupCode, knownStartupCodes } from "./startup-codes.js";
/**
 * 起動応答レコードなら解析する。違えば `undefined`。
 *
 * **判定は応答コードの形で行う**（英字/数字 1 文字＋数字 3 桁）。
 * 通常のデータストリームを誤って食べると画面が出なくなるため、形が合わないものは
 * 起動応答として扱わない。読み位置 `(6 + data[6]) + 5` は tn5250 の `printsession.c:222-235` と同じ。
 */
export declare function parseStartupResponse(record: Uint8Array): StartupResponse | undefined;
//# sourceMappingURL=startup-record.d.ts.map