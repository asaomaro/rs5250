/** database のサーバー ID（signon は 0xE009） */
export declare const DB_SERVER_ID = 57348;
/** database の応答はすべてこの ReqRep ID で返る */
export declare const DB_REPLY_ID = 10240;
/** 要求・応答の template 長 */
export declare const DB_TEMPLATE_LEN = 20;
/** 要求 ID */
export declare const DB_REQ: {
    /** ロケーターから LOB の本体を取る */
    readonly retrieveLobData: 6166;
    /**
     * ロケーターを解放する。原典 `DBSQLRequestDS.FUNCTIONID_FREE_LOB`。
     * パラメータは**ロケーターハンドル 1 つだけ**で、ORS は RETURN_DATA のみ
     * （`20260801-lob-batch-retrieval-research`）
     */
    readonly freeLob: 6169;
    readonly prepare: 6144;
    readonly describe: 6145;
    readonly describeParameterMarker: 6146;
    readonly prepareAndDescribe: 6147;
    readonly openAndDescribe: 6148;
    readonly execute: 6149;
    readonly executeImmediate: 6150;
    readonly commit: 6151;
    readonly closeCursor: 6154;
    readonly fetch: 6155;
    readonly openDescribeFetch: 6158;
    readonly setServerAttributes: 8064;
    /**
     * パラメータマーカーのディスクリプタを登録する。
     * ハンドルは template の **parameterMarkerHandle 欄**に載る（RPB ハンドルとは別欄）。
     */
    readonly changeDescriptor: 7680;
    /** RPB（要求パラメータブロック）作成。作る RPB のハンドルは template に載せる */
    readonly createRpb: 7424;
    readonly deleteRpb: 7426;
};
/**
 * ORS（Operational Result Set）bitmap のフラグ。
 *
 * **どのビットを立てるかで応答の中身が変わる**。とくに列定義は
 * `dataFormat` だけでは簡易形式（CP 0x3805）で返り、型・CCSID が取れない。
 * `extendedColumnDescriptors` を併せて立てると拡張形式（CP 0x3812）になる。
 */
export declare const ORS: {
    readonly sendReplyImmediately: 2147483648;
    readonly messageId: 1073741824;
    readonly firstLevelText: 536870912;
    readonly secondLevelText: 268435456;
    readonly dataFormat: 134217728;
    readonly resultData: 67108864;
    readonly sqlca: 33554432;
    readonly serverAttributes: 16777216;
    readonly parameterMarkerFormat: 8388608;
    readonly replyRleCompressed: 262144;
    /** 列定義を拡張形式（CP 0x3812）で返させる */
    readonly extendedColumnDescriptors: 131072;
};
/**
 * パラメータのコードポイント（database 固有）。
 *
 * **要求側と応答側で同じ番号が別の意味を持つ**ので注意。
 * 例: 0x3807 は要求では「SQL 文テキスト」、応答では「SQLCA」。
 * 推測せず原典（DatabaseConnection の書き出し・解析処理）に合わせること。
 */
export declare const DB_CP: {
    /** 文名。CCSID 37 の EBCDIC */
    readonly prepareStatementName: 14342;
    /** SQL 文テキスト。CCSID 13488（UTF-16） */
    readonly sqlStatementText: 14343;
    /** オープン属性（1 バイト） */
    readonly openAttributes: 14345;
    /** describe オプション（1 バイト） */
    readonly describeOption: 14346;
    /** カーソル名。CCSID 37 の EBCDIC */
    readonly cursorName: 14347;
    /** ブロッキング係数（4 バイト） */
    readonly blockingFactor: 14348;
    /** SQL 文の種別（2 バイト） */
    readonly sqlStatementType: 14354;
    /**
     * サーバー属性の日付書式（2 バイト）。setServerAttributes(0x1F80) でのみ使う。
     * **指定しないとジョブの既定書式になり、年が 2 桁で返る**（例 26-07-18）。
     */
    readonly serverDateFormat: 14343;
    /** サーバー属性の時刻書式（2 バイト） */
    readonly serverTimeFormat: 14344;
    /**
     * 拡張列記述子オプション（1 バイト）。
     * **これを 0xF1 で指定しないと列定義が拡張形式(0x3812)で返らず、
     * 簡易形式(0x3805)になって列の型・CCSID が取れない。**
     */
    readonly extendedColumnDescriptorOption: 14377;
    /** 拡張データ形式の使用（1 バイト）。0xF2 = V5R4 以降の超拡張 */
    readonly useExtendedFormats: 14369;
    /** LOB フィールドしきい値（4 バイト）。**これ以下はインラインで丸ごと返る** */
    readonly lobFieldThreshold: 14370;
    /** 超拡張列定義 */
    readonly superExtendedDataFormat: 14354;
    /** 拡張結果データ */
    readonly extendedResultData: 14350;
    /** --- ロケーター経由の LOB 取得（要求 0x1816） --- */
    readonly lobLocatorHandle: 14360;
    readonly lobRequestedSize: 14361;
    readonly lobStartOffset: 14362;
    readonly lobTranslateIndicator: 14341;
    readonly lobReturnCurrentLength: 14369;
    /** 応答: LOB データ長 */
    readonly lobDataLength: 14352;
    /** 応答: LOB 本体（CCSID(2) + 長さ(4) + データ） */
    readonly lobData: 14351;
    /**
     * 列定義。実機（IBM i 7.5）は拡張列記述子を要求してもこの CP（元形式）で返す。
     * 型・長さ・位取り・精度・CCSID・列名がすべて含まれるため実用上これで足りる。
     */
    readonly dataFormat: 14341;
    /** 拡張結果データ（NULL 指標 ＋ 行データ） */
    /**
     * 応答: 結果データ（NULL 指標 ＋ 行データ）。
     * 実機（IBM i 7.5）は元形式のこの CP で返す（拡張形式 0x380E ではない）。
     */
    readonly resultData: 14342;
    /** SQLCA（SQLCODE / SQLSTATE） */
    readonly sqlca: 14343;
    /** 応答: super extended なマーカー形式。**結果列の形式と同一の並び** */
    readonly parameterMarkerFormat: 14355;
    /** 要求: マーカー形式の登録（changeDescriptor に載せる） */
    readonly extendedParameterMarkerFormat: 14366;
    /** 要求: マーカーの値。20 バイトヘッダー ＋ 指標 ＋ 行データ */
    readonly extendedParameterMarkerData: 14367;
    /** 応答: メッセージ ID（診断ビットを立てたときに返る） */
    readonly messageId: 14337;
    /** 応答: メッセージ本文（同上） */
    readonly messageText: 14338;
};
/** 応答 template（40 バイトヘッダーの 20〜39） */
export interface DbTemplate {
    orsBitmap: number;
    compressed: boolean;
    returnOrsHandle: number;
    returnDataFunctionId: number;
    requestDataFunctionId: number;
    /** 0 以外がエラー */
    rcClass: number;
    /** rcClass が 0 以外のときの詳細 */
    rcClassReturnCode: number;
}
/**
 * 応答フレームの template を解釈する。
 *
 * フレーム全体の長さ検査と ReqRep ID の確認もここで行う
 * （`parseReply` はパラメータ列だけを見るため、database 固有の妥当性は別に確かめる）。
 */
export declare function parseDbTemplate(frame: Uint8Array): DbTemplate;
/** 要求の template を組み立てる（20 バイト） */
export declare function buildDbTemplate(opts: {
    orsBitmap: number;
    rpbHandle: number;
    parameterCount: number;
    parameterMarkerHandle?: number;
}): Uint8Array;
/**
 * template のエラーを判定する。`rcClass` が 0 以外なら失敗。
 *
 * SQL 固有のエラー（SQLCODE / SQLSTATE）は SQLCA パラメータに載るため、
 * ここでは**プロトコル層の失敗**だけを見る。
 */
export declare function isDbTemplateError(t: DbTemplate): boolean;
//# sourceMappingURL=db-datastream.d.ts.map