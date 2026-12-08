/** ネットワーク印刷サーバーのサーバー ID */
export declare const NP_SERVER_ID = 57347;
/** テンプレート長（操作 ID 2 ＋ フラグ 4 ＋ 戻りコード 2 ＋ EO 4） */
export declare const NP_TEMPLATE_LEN = 12;
/** コードポイント列の開始位置 */
export declare const NP_CODEPOINT_OFFSET: number;
/** 操作 ID */
export declare const NP_ACTION: {
    readonly create: 1;
    readonly open: 2;
    readonly read: 3;
    readonly write: 4;
    readonly close: 5;
    readonly hold: 6;
    readonly release: 7;
    readonly start: 8;
    readonly end: 9;
    readonly delete: 10;
    readonly move: 11;
    readonly send: 12;
    readonly changeAttributes: 14;
    readonly retrieveAttributes: 15;
    /** MSGW の検出に使える（本作業では未実装） */
    readonly retrieveMessage: 17;
    /** MSGW への応答に使える（本作業では未実装） */
    readonly answerMessage: 18;
};
/** オブジェクト種別（ReqRep ID として使う） */
export declare const NP_OBJECT: {
    readonly spooledFile: 1;
    readonly writerJob: 2;
    readonly outputQueue: 4;
};
/** コードポイント ID（原典 NPCodePoint の定義） */
export declare const NP_CP: {
    readonly spooledFileId: 1;
    readonly writerJobId: 2;
    readonly outputQueueId: 3;
    readonly printerFileId: 4;
    readonly printerDeviceId: 5;
    readonly selection: 6;
    readonly attributeList: 7;
    /** 属性値。CPF メッセージもここに載る */
    readonly attributeValue: 8;
    readonly data: 9;
    readonly targetSpooledFileId: 11;
    readonly spooledFileHandle: 12;
    readonly messageHandle: 13;
    readonly libraryId: 14;
};
/** 属性 ID（PrintObject の ATTR_*） */
export declare const NP_ATTR: {
    readonly jobName: 59;
    readonly jobNumber: 60;
    readonly jobUser: 62;
    readonly spooledFileName: 104;
    readonly spooledFileNumber: 105;
    /** READ で「何バイト読むか」を指定する */
    readonly numberOfBytes: 125;
    readonly messageText: 128;
    readonly messageHelp: 129;
    /** 応答（返答を書き込む／期待される返答の種類） */
    readonly messageReply: 130;
    readonly messageType: 142;
    readonly messageId: 147;
};
/**
 * 属性値。
 *
 * **文字列は固定長で空白詰めにする**——ホストは属性ごとに決まった長さで読むため、
 * 詰めずに送ると隣の値を巻き込む（実機で "USER681803" のように値が重なって
 * CPF3342「ジョブが見つからない」になった）。
 */
export type NpAttribute = {
    id: number;
    type: "string";
    value: string;
    length: number;
}
/**
 * NUL 終端の EBCDIC 文字列（固定長ではない）。
 *
 * メッセージ応答（MSGREPLY）はホストが**末尾 NUL で長さを判断する**。空白詰めの固定長で
 * 送ると応答が届かない（answerMessage が rc=0x0009 で失敗した）。JTOpen も文字列属性は
 * `new byte[len+1]` に詰めて末尾を 0 にしている（NPAttrString.buildHostString）。
 */
 | {
    id: number;
    type: "stringz";
    value: string;
} | {
    id: number;
    type: "int";
    value: number;
};
/** 属性ごとの固定長 */
export declare const NP_ATTR_LEN: {
    readonly jobName: 10;
    readonly jobUser: 10;
    readonly jobNumber: 6;
    readonly spooledFileName: 10;
};
/**
 * 属性リストを組み立てる。
 *
 * 配置: 件数(2) ＋ 要素長(2) ＋ [エントリ 12 バイト] × n ＋ 値の実体
 * エントリ: ID(2) ＋ 型(2) ＋ **値長(4) ＋ 値オフセット(4)**（この順序。逆にすると値が空で届く）
 *
 * **値オフセットはコードポイントの LL/CP ヘッダー 6 バイトを含めた位置**——
 * データ部の先頭からではない。ここを誤ると CPF3C58「ジョブ名が無効」になる。
 */
export declare function buildAttributeList(attributes: readonly NpAttribute[]): Uint8Array;
/** NUL 終端の EBCDIC（可変長）。ホストが末尾 NUL で長さを判断する属性用 */
export declare function ebcdicNulTerminated(text: string): Uint8Array;
/** 空白詰めの EBCDIC */
export declare function padEbcdic(text: string, length: number): Uint8Array;
/** コードポイント */
export interface NpCodePoint {
    id: number;
    data: Uint8Array;
}
/** 要求を組み立てる */
export declare function buildNpRequest(opts: {
    objectType: number;
    action: number;
    codePoints: readonly NpCodePoint[];
}): Uint8Array;
/** 解析済みの応答 */
export interface NpReply {
    /** 0 が成功 */
    returnCode: number;
    codePoints: NpCodePoint[];
}
/** 応答を解釈する */
export declare function parseNpReply(frame: Uint8Array): NpReply;
/** 指定 ID のコードポイントを探す */
export declare function findCodePoint(reply: NpReply, id: number): Uint8Array | undefined;
/** 戻りコード（応答テンプレートの 2 バイト） */
export declare const NP_RC: {
    readonly ok: 0;
    readonly notAuthorized: 8;
    /** CPF メッセージがコードポイントに載っている */
    readonly cpfMessage: 9;
    readonly readIncomplete: 18;
    /** これ以上読むものが無い（エラーではない） */
    readonly readEof: 19;
    readonly spooledFileNoMessage: 14;
    readonly returnCodePointMissing: 25;
};
/**
 * 属性 ID リスト（`RETRIEVE_MESSAGE` で「どの属性が欲しいか」を指定する）。
 *
 * 配置: 件数(2) ＋ 要素長(2、常に 2) ＋ [属性 ID(2)] × n
 *
 * 参照: JTOpen 本体の NPCPAttributeIDList に対応する。
 */
export declare function buildAttributeIdList(ids: readonly number[]): Uint8Array;
/** 属性リストを解釈して ID → 値の対応にする（`buildAttributeList` の逆） */
export declare function parseAttributeList(data: Uint8Array): Map<number, Uint8Array>;
//# sourceMappingURL=netprint-datastream.d.ts.map