/** コマンドサーバーのサーバー ID（signon は 0xE009、database は 0xE004） */
export declare const COMMAND_SERVER_ID = 57352;
/** 要求 ID */
export declare const CMD_REQ: {
    readonly exchangeAttributes: 4097;
    readonly runCommand: 4098;
    readonly callProgram: 4099;
};
/** メッセージのコードポイント */
export declare const MSG_CP: {
    /** 長さ前置の形式（新しいサーバー） */
    readonly extended: 4358;
    /** 固定長の形式（古いサーバー） */
    readonly original: 4354;
};
/** プログラム呼び出しのパラメータ。応答でも同じ CP で返る */
export declare const CP_PARAMETER = 4355;
/**
 * この実装が対応する最小データストリームレベル。
 *
 * 10 未満はコマンド文字列を CCSID 37 / CP 0x1101 で送る別経路になる。
 * 実機（PUB400 はレベル 11）で確認する手段が無いため未対応とし、
 * **黙って誤った書式を送らない**（紛らわしい「コマンドが見つからない」になる）。
 */
export declare const MIN_DATASTREAM_LEVEL = 10;
/** 戻りコード: 成功 */
export declare const RC_OK = 0;
/** 戻りコード: 失敗（メッセージあり） */
export declare const RC_FAILED_WITH_MESSAGES = 1024;
/**
 * 交換属性応答で「失敗ではなく**警告**」として扱う戻りコード（JTOpen 準拠）。
 *
 * JTOpen（jtopenlite）の `CommandConnection.getConnection()` がこの通りに無視している
 * （`archived/jtopenlite/com/ibm/jtopenlite/command/CommandConnection.java` の
 * `commandExchangeAttributes` 応答判定。原典を直読して 6 件の一致を確認済み）。
 *
 * いずれも接続は継続でき、**サーバーが既定値にフォールバックしたことを示すだけ**。
 * ここに無い値は本当のプロトコルエラーとして扱う（安全側は変えない）。
 *
 * 実害の例: 既定で送る NLV="2924"（英語）が入っていない日本語システムでは 0x0106 が返る。
 * これを致命扱いすると**コマンドサーバー接続そのものが失敗**し、ジョブ一覧・オブジェクト一覧・
 * ユーザー一覧・CL 実行・プログラム呼び出しが**まとめて使えなくなる**（実機で発生）。
 */
export declare const EXCHANGE_ATTRIBUTES_WARNING_RC: ReadonlyMap<number, string>;
/** 応答の戻りコード（2 バイト）とメッセージ件数（2 バイト）の位置 */
export declare const REPLY_RC_OFFSET = 20;
export declare const REPLY_MESSAGE_COUNT_OFFSET: number;
export declare const REPLY_MESSAGES_OFFSET: number;
/**
 * 交換属性要求（0x1001）。
 *
 * **接続時に必ず送る**——これでデータストリームレベルが分かり、
 * コマンド文字列の書式が決まる。送らずにコマンドを投げると応答が解釈不能になる。
 *
 * @param nlv 各国語版（既定 "2924" = 英語）
 */
export declare function buildExchangeAttributesRequest(nlv?: string): Uint8Array;
/** 交換属性の応答 */
export interface CommandServerInfo {
    ccsid: number;
    /** 例 "2924" */
    nlv: string;
    /** VRM 表記。例 "V7R5M0" */
    version: string;
    /** コマンド書式の分岐に使う */
    datastreamLevel: number;
    /** 戻りコードが警告扱いだった場合のみ、その内容（成功時は undefined） */
    warning?: string;
}
/**
 * 交換属性の応答を解釈する。
 *
 * **template 長を決め打ちせず、フレームが宣言した値を検証する**——
 * 前段 signon で「パラメータ開始位置を決め打ちして壊れる」問題を踏んでいるため、
 * 想定外の長さなら黙って誤った位置を読まずに失敗させる。
 */
export declare function parseExchangeAttributesReply(frame: Uint8Array): CommandServerInfo;
/**
 * コマンド実行要求（0x1002）。
 *
 * レベル 10 以上のみ——コマンドは UTF-16BE、CP 0x1104、CCSID を 4 バイト前置する。
 */
export declare function buildRunCommandRequest(command: string): Uint8Array;
/** プログラム呼び出しのパラメータ */
export type ProgramParameter = {
    type: "in";
    data: Uint8Array;
} | {
    type: "out";
    length: number;
} | {
    type: "inout";
    data: Uint8Array;
    length: number;
} | {
    type: "null";
};
/** そのパラメータが必要とする最大長（入力と出力の大きい方） */
export declare function paramMaxLength(p: ProgramParameter): number;
/** プログラム呼び出し要求（0x1003） */
export declare function buildCallProgramRequest(program: string, library: string, params: readonly ProgramParameter[]): Uint8Array;
//# sourceMappingURL=command-datastream.d.ts.map