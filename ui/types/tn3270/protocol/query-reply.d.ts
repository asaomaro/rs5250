import { type Model3270 } from "../telnet/terminal-type.js";
/**
 * 構造化フィールドの Query / Query Reply。
 *
 * ## なぜ要るか
 *
 * **IBM i は接続直後に Query を撃ち、応答を待ってから画面を出す**（実測）。
 * 応答しないと画面が来ないまま止まる——実際、これを実装せずに pub400 へ繋いだら
 * 交渉だけ成功して沈黙した。Hercules（MVS 3.8j）は Query を撃ってこないので、
 * TK4- だけで検証していた間は必要性に気づけなかった。
 *
 * ## 受信側（Query）
 *
 * IBM i が送ってきた実バイト（telnet の二重化を解いた後）:
 * ```
 * 11 00 00 01 ff 02
 * ^^ WSF(SNA 系)
 *    ^^^^^ 長さ 0（＝レコード末尾まで）
 *          ^^ type=01 Read Partition
 *             ^^ パーティション 0xff（全体）
 *                ^^ opcode=02 Query
 * ```
 *
 * ## 送信側（Query Reply）
 *
 * `AID(0x88)` に続けて `LL LL 81 <種別> <データ>` を並べる。
 * 種別と中身は **s3270 が同じホストへ返したものを実測**して決めた
 * （`artifacts/ibmi.trc`）。**申告するのは実際に持っている機能だけ**にする——
 * 無い機能を申告すると、ホストがそれを前提にしたデータを送ってくる。
 */
/**
 * 構造化フィールドの種別（実測。s3270 の復号名と突き合わせて確定）。
 *
 * IBM i は **1 レコードに複数の SF を詰めてくる**——画面本体（`OUTBOUND_3270DS`）の後ろに
 * `SET_REPLY_MODE` が続く、という形を実測した。**全部を走査しないと後半を取りこぼす。**
 */
export declare const SF_TYPE: {
    /** Read Partition（Query 要求がここに入る） */
    readonly READ_PARTITION: 1;
    /** Set Reply Mode。こちらから返すものは無い */
    readonly SET_REPLY_MODE: 9;
    /** **Outbound 3270DS**——通常のデータストリームを包む封筒。中身を展開して適用する */
    readonly OUTBOUND_3270DS: 64;
    /** 端末 → ホストの Query Reply */
    readonly QUERY_REPLY: 129;
};
/** Read Partition の opcode */
export declare const RP_OP: {
    readonly QUERY: 2;
    readonly QUERY_LIST: 3;
};
/** Query Reply の種別（実測で s3270 が返していたもののうち、こちらが実装している範囲） */
export declare const QR: {
    readonly SUMMARY: 128;
    readonly USABLE_AREA: 129;
    readonly ALPHANUMERIC_PARTITIONS: 132;
    readonly CHARACTER_SETS: 133;
    readonly COLOR: 134;
    readonly HIGHLIGHTING: 135;
    readonly IMPLICIT_PARTITION: 166;
};
/** 端末 → ホストの構造化フィールド応答に使う AID（実測: s3270 が 0x88 で始めていた） */
export declare const AID_STRUCTURED_FIELD = 136;
/** レコードから切り出した 1 つの構造化フィールド */
export interface StructuredField {
    type: number;
    /** 種別に続く中身（`LL LL type` を除いた部分） */
    body: Uint8Array;
}
/**
 * `Write Structured Field` レコードを構造化フィールドの列に分解する。
 *
 * **長さ 0 は「レコード末尾まで」**（実測: IBM i の Query は `11 00 00 01 ff 02` で
 * 長さ 0 を使ってくる）。
 */
export declare function splitStructuredFields(record: Uint8Array): StructuredField[];
export interface QueryRequest {
    kind: "query" | "query-list";
    partition: number;
}
/** Read Partition の中身が Query 要求ならそれを返す */
export declare function asQueryRequest(sf: StructuredField): QueryRequest | null;
export interface QueryReplyOptions {
    model?: Model3270;
    /** 拡張属性（色・ハイライト）を申告するか。3278 系なら false */
    extendedAttributes?: boolean;
    /**
     * **DBCS 対応を申告するか。**
     *
     * 日本語 IBM i は、DBCS を申告しないと**画面を出さずに黙る**（実測）。
     * 英語ホスト（pub400 / MVS 3.8j）は申告の有無にかかわらず画面を出すので、
     * TK4- と pub400 だけで試していた間はこの必要性に気づけなかった。
     */
    dbcs?: boolean;
}
/**
 * Query Reply を組み立てる。
 *
 * **申告する範囲**: Summary / UsableArea / AlphanumericPartitions / CharacterSets /
 * ImplicitPartition ＋（拡張属性ありなら）Color / Highlighting。
 * DDM・RPQ Names・Reply Modes は**実装していないので申告しない**。
 */
export declare function buildQueryReply(opts?: QueryReplyOptions): Uint8Array;
//# sourceMappingURL=query-reply.d.ts.map