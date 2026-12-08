/** ヘッダー長。応答の戻りコードはこの直前（オフセット 20）から 4 バイト */
export declare const HEADER_LEN = 20;
/**
 * 応答パラメータ列の通常の開始オフセット（ヘッダー 20 ＋ template 4）。
 * 応答の戻りコードは template（長さ 4）として運ばれるため、実際の開始位置は
 * ヘッダーが宣言する template 長から求める（parseReply 参照）。
 */
export declare const REPLY_PARAM_OFFSET = 24;
/** LL(4) ＋ CP(2) */
export declare const PARAM_PREFIX_LEN = 6;
/** サーバー ID。ポートではなくデータストリーム上の宛先 */
export declare const SERVER_ID: {
    readonly signon: 57353;
};
/** 要求/応答の種別（ReqRep ID） */
export declare const REQREP: {
    /** 乱数シード交換（signon 以外のサーバー） */
    readonly exchangeRandomSeeds: 28673;
    /** サーバー開始（signon 以外のサーバー） */
    readonly startServer: 28674;
    /** 交換属性（signon） */
    readonly signonExchangeAttributes: 28675;
    /** signon 情報＝認証（signon） */
    readonly signonInfo: 28676;
};
/** パラメータのコードポイント */
export declare const CP: {
    readonly version: 4353;
    readonly datastreamLevel: 4354;
    readonly seed: 4355;
    readonly userId: 4356;
    readonly password: 4357;
    readonly clientCcsid: 4371;
    readonly serverCcsid: 4372;
    readonly passwordLevel: 4377;
    readonly returnErrorMessages: 4392;
    readonly jobName: 4383;
};
/** 1 つの LL/CP パラメータ */
export interface Param {
    cp: number;
    value: Uint8Array;
}
/** 要求データストリームを組み立てる */
export declare function buildRequest(opts: {
    serverId: number;
    reqRep: number;
    /** ReqRep ID の直後に置く固定長部（signon 情報要求の「暗号化種別」等）。既定は空 */
    template?: Uint8Array;
    params: Param[];
}): Uint8Array;
/** 解析済みの応答 */
export interface Reply {
    /** 0 が成功。意味は return-codes.ts で分類する */
    returnCode: number;
    params: Param[];
}
/**
 * 応答データストリームを解析する。
 * 先頭 4 バイトの全体長と実バイト数が一致していることは呼び出し側（フレーム分割）が保証する。
 *
 * 応答は戻りコード 4 バイトを template として運ぶ（実機の交換属性応答も template 長 4）。
 * パラメータ列の開始位置は 24 を決め打ちせず、ヘッダーが宣言する template 長から求める。
 */
export declare function parseReply(data: Uint8Array): Reply;
/** 最初に見つかった当該 CP の値。無ければ undefined */
export declare function findParam(reply: Reply, cp: number): Uint8Array | undefined;
/** 当該 CP を符号なし整数として読む（1/2/4 バイト）。無ければ undefined */
export declare function findUint(reply: Reply, cp: number): number | undefined;
/** 数値のパラメータ値を作る */
export declare function uintParam(cp: number, value: number, width: 1 | 2 | 4): Param;
//# sourceMappingURL=datastream.d.ts.map